//! End-to-end ingestion pipeline for one Release input (S1-04).
//!
//! This is the CMA/MQS vertical slice wired on the earlier packets:
//!
//! 1. **discover/ready** — create the operation and record Durability milestones;
//! 2. **inspect** — verified media facts (`ffprobe` + bounded decode);
//! 3. **resolve** — conservative billing parsing, scoped Artist/Release/Track
//!    resolution and S0-03 admission with required facts;
//! 4. **publish** — exact-byte reuse before any conversion, otherwise prepare and
//!    atomically publish through the storage boundary, then fingerprint evidence;
//! 5. **commit** — Track, credits, asset, verified location, preferred reference
//!    and membership in one PostgreSQL transaction.
//!
//! Identity, audio and membership are independent decisions. A required-field
//! failure becomes a durable review case and publishes nothing for that Track;
//! it never fabricates a title, year, Artist or Track. Preferred-audio upgrades
//! are **not** performed automatically: the reference policy keeps the incumbent
//! until V23 calibration (S0-03/S1-04).

use std::path::PathBuf;

use melodee_domain::artist::ArtistKind;
use melodee_domain::credit::{
    CreditPosition, CreditRole, TrackCredit, TrackCredits, parse_billing, parse_title_features,
};
use melodee_domain::ids::{ArtistId, ReleaseId};
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::quality::{
    AdmissionPolicy, AudioFacts, CandidateMetadata, FieldName, FieldScoreInput,
    MediaFormat as QualityFormat, QualityPolicy, ReasonCode, ScoreGroup, SourceLineage, TrustLevel,
    assess_audio, assess_metadata, combined_display_score,
};
use melodee_domain::release::{ReleaseClassification, ReleaseKind, ReleaseYear};
use melodee_domain::reporting::{
    AudioDisposition, CommittedEffects, IngestionOutcome, MembershipAction, MetadataEffect,
    Milestone, OperationId, SourceGeneration, TerminalOutcome, Timestamp,
};
use melodee_domain::text::{DisplayText, search_key};
use sqlx::PgPool;

use crate::cancel::CancellationToken;
use crate::ingest::source;
use crate::jobs_runtime::EffectFence;
use crate::media::{self, MediaFacts, MediaStep, WorkDir, fingerprint};
use crate::metrics::{INGESTION, Stage, StageOutcome, StageTimer};
use crate::storage::{MediaFormat, Volume};
use crate::store::StoreError;
use crate::store::catalog::{self, ArtistResolution, ReleaseRef, ReleaseResolution, TrackRef};
use crate::store::fingerprint as fingerprint_store;
use crate::store::ingest as ingest_store;
use crate::store::ingest::{
    AssetFacts, CommitTrackInput, LocationInput, MembershipInput, NewTrackCredit, TrackTarget,
};
use crate::store::reporting::{self, NewOperation, RecordOutcome};
use crate::store::review::{self, NewReview};

/// One resolved credit line supplied by the caller/source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditLine {
    /// Billing text exactly as observed.
    pub billing: String,
    /// The role this participation is claimed for.
    pub role: CreditRole,
    /// Artist kind used only if the identity must be created.
    pub kind: ArtistKind,
}

/// Release-level main attribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainArtistInput {
    /// A single billing or ensemble name.
    Billing {
        /// Observed billing.
        name: String,
        /// Kind used only when creating the identity.
        kind: ArtistKind,
    },
    /// The reserved Various Artists identity for a confirmed collection.
    VariousArtists,
}

/// One accepted Track input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackInput {
    /// Source file.
    pub source: PathBuf,
    /// Identity observed during discovery; the pipeline refuses a replaced file.
    pub source_identity: Option<crate::ingest::source::FileIdentity>,
    /// Track title as observed.
    pub title: String,
    /// Disc context.
    pub disc: DiscNumber,
    /// Release-membership position.
    pub position: TrackNumber,
    /// Structured or raw credits.
    pub credits: Vec<CreditLine>,
    /// Whether this is an accepted addition beyond the original sequence.
    pub is_addition: bool,
    /// Justified contextual title override.
    pub display_title: Option<DisplayText>,
    /// Compact source-edition provenance.
    pub source_edition: Option<String>,
    /// Segment of a single-file CUE lossless image, when applicable.
    pub segment: Option<media::MediaSegment>,
}

/// A complete Release input for one ingest operation.
#[derive(Debug, Clone)]
pub struct ReleaseInput {
    /// Reporting operation identity chosen by the caller.
    pub operation: OperationId,
    /// Source generation.
    pub generation: SourceGeneration,
    /// Source namespace, e.g. the inbound location name.
    pub source_namespace: String,
    /// Canonical Release title.
    pub title: String,
    /// Real or Virtual Release.
    pub kind: ReleaseKind,
    /// Independent classification.
    pub classification: ReleaseClassification,
    /// Main Release Artist.
    pub main_artist: MainArtistInput,
    /// Original canonical year. A reissue input never replaces an existing one.
    pub year: ReleaseYear,
    /// Discovered release root. Every Track path must remain beneath it and is
    /// reopened component-by-component without following symlinks.
    pub source_root: PathBuf,
    /// Ordered Track inputs.
    pub tracks: Vec<TrackInput>,
}

/// Stable review reason for ADR-0052 membership slot variant conflicts: the
/// observation's `(release, disc, position)` slot is held by a different
/// canonical Track.
const MEMBERSHIP_VARIANT_CONFLICT: &str = "ingest.membership_variant_conflict";

/// What the pipeline did with one Track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackAction {
    /// New Track and/or preferred asset published.
    Published,
    /// Existing canonical audio reused; only membership/metadata work was needed.
    Reused,
    /// Required fields or identity evidence were insufficient; retained for review.
    Review,
    /// Input cannot be accepted (unreadable, unsupported, no audio).
    Rejected,
}

/// Per-Track result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackReport {
    /// Membership position.
    pub position: TrackNumber,
    /// Observed title.
    pub title: String,
    /// The action taken.
    pub action: TrackAction,
    /// Canonical Track, when resolved.
    pub track: Option<TrackRef>,
    /// Published or reused asset, when one exists.
    pub asset_id: Option<melodee_domain::MediaAssetId>,
    /// Content digest, when available.
    pub digest: Option<String>,
    /// Stable reason, when the action is Review/Rejected.
    pub reason: Option<ReasonCode>,
}

/// One durable review case opened by the pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewOutcome {
    /// Subject string.
    pub subject: String,
    /// Stable reason.
    pub reason: String,
    /// Missing required fields.
    pub missing_fields: Vec<String>,
}

/// Aggregate report for one Release input.
#[derive(Debug, Clone)]
pub struct ReleaseReport {
    /// Canonical Release; `None` when every Track was rejected/reviewed before any
    /// Release identity was needed.
    pub release: Option<ReleaseRef>,
    /// Per-Track results in input order.
    pub tracks: Vec<TrackReport>,
    /// Committed effect counters (never attempt counts).
    pub effects: CommittedEffects,
    /// Review cases opened by this run.
    pub reviews: Vec<ReviewOutcome>,
    /// The reporting outcome ready for `ingest::complete_success`.
    pub outcome: IngestionOutcome,
    /// Elapsed wall time.
    pub elapsed_ms: u64,
}

/// Pipeline failure.
#[derive(Debug)]
pub enum IngestError {
    /// Database/catalog failure.
    Store(StoreError),
    /// Media inspection/publication failure.
    Media(media::MediaError),
    /// The durable job observed cancellation at a safe boundary.
    Cancelled,
    /// The attempt no longer owns the job lease; no further effect may commit.
    Fenced,
    /// An identity scope has multiple evidenced candidates.
    Ambiguous {
        /// What is ambiguous.
        scope: &'static str,
        /// Number of candidates.
        candidates: usize,
    },
}

impl IngestError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Store(error) => error.reason_code(),
            Self::Media(error) => error.reason_code(),
            Self::Cancelled => "ingest.cancelled",
            Self::Fenced => "ingest.fenced",
            Self::Ambiguous { .. } => "ingest.identity_ambiguous",
        }
    }
}

impl core::fmt::Display for IngestError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "{error}"),
            Self::Media(error) => write!(formatter, "{error}"),
            Self::Cancelled => formatter.write_str("ingestion was cancelled"),
            Self::Fenced => formatter.write_str("the job lease was lost"),
            Self::Ambiguous { scope, candidates } => {
                write!(formatter, "{scope} has {candidates} evidenced candidates")
            }
        }
    }
}

impl core::error::Error for IngestError {}

impl From<StoreError> for IngestError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::StaleAttempt => Self::Fenced,
            other => Self::Store(other),
        }
    }
}

impl From<media::MediaError> for IngestError {
    fn from(error: media::MediaError) -> Self {
        Self::Media(error)
    }
}

/// Ingest one Release input end to end.
///
/// Audio publication is a separate filesystem step from the Catalog commit; a
/// failure after publication leaves a deterministic, reclaimable object but no
/// half-registered playable Track.
///
/// # Errors
/// Returns [`IngestError`] for an ambiguous identity scope, unrecoverable storage
/// failure or database error. Per-Track admission/readiness failures are reported
/// in the result instead.
#[allow(clippy::too_many_lines)] // one linear pipeline reads better than hidden phases
pub async fn ingest_release(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_epoch: u64,
    input: &ReleaseInput,
    workspace: &WorkDir,
    now: Timestamp,
) -> Result<ReleaseReport, IngestError> {
    ingest_release_with_cancel(
        pool,
        volume,
        volume_id,
        owner_epoch,
        input,
        workspace,
        now,
        CancellationToken::new(),
    )
    .await
}

/// Ingest a Release with a caller-supplied cancellation predicate checked at
/// safe per-Track boundaries.
///
/// # Errors
/// Returns [`IngestError::Cancelled`] when the predicate requests a stop, plus
/// the normal store/media/identity failures.
///
/// # Automatic cover detection
/// When the run resolves a canonical Release and no ingestion error occurred,
/// [`crate::ingest::cover`] is consulted once: a conventional cover file or a
/// size-verified embedded picture becomes an `auto_ingest` artwork revision
/// only if the Release has no current artwork. This step is best-effort and
/// never changes the ingest result.
///
/// The returned cover outcome is `None` when no Release identity was resolved.
pub async fn ingest_release_with_artwork(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_epoch: u64,
    input: &ReleaseInput,
    workspace: &WorkDir,
    now: Timestamp,
) -> Result<(ReleaseReport, Option<super::cover::CoverOutcome>), IngestError> {
    let report =
        ingest_release(pool, volume, volume_id, owner_epoch, input, workspace, now).await?;
    // The combined entry point has no watcher context, so no release-root
    // cover roots are supplied (ADR-0065); the ingest handler passes them for
    // watcher-created jobs.
    let cover = attach_cover_for_report(pool, volume, volume_id, input, &report, &[], now).await;
    if let Some(release) = report.release.as_ref() {
        let _ = super::cover::attach_artist_artwork(
            pool,
            volume,
            volume_id,
            release.public_id.as_uuid(),
            &input.source_root,
            &[],
            now,
        )
        .await;
        let _ = super::cover::attach_legacy_artwork_gallery(
            pool,
            volume,
            volume_id,
            release.public_id.as_uuid(),
            &input.source_root,
            &[],
            now,
        )
        .await;
    }
    Ok((report, cover))
}

/// Best-effort automatic cover attachment for the Release a report resolved.
///
/// Returns `None` when the run resolved no canonical Release. Every failure is
/// reported through the returned [`super::cover::CoverOutcome`], never through
/// an error, so audio ingestion is never held hostage by cover handling.
///
/// `cover_roots` are the release-root cover directories of a nested watcher
/// candidate (ADR-0065); they are searched after the Release's own source tree
/// and only contribute their direct children.
pub async fn attach_cover_for_report(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    input: &ReleaseInput,
    report: &ReleaseReport,
    cover_roots: &[std::path::PathBuf],
    now: Timestamp,
) -> Option<super::cover::CoverOutcome> {
    let release = report.release.as_ref()?;
    let audio: Vec<std::path::PathBuf> = input
        .tracks
        .iter()
        .map(|track| track.source.clone())
        .collect();
    Some(
        super::cover::attach_release_cover(
            pool,
            volume,
            volume_id,
            release.public_id.as_uuid(),
            &input.source_root,
            cover_roots,
            &audio,
            now,
        )
        .await,
    )
}

fn live_identity_title(title: &str, classification: ReleaseClassification) -> String {
    if classification == ReleaseClassification::Live
        && !title.trim_end().to_ascii_uppercase().ends_with("(LIVE)")
    {
        format!("{} (LIVE)", title.trim_end())
    } else {
        title.to_owned()
    }
}

/// Ingest with a cancellation predicate checked at safe Track boundaries.
#[allow(clippy::too_many_arguments)]
pub async fn ingest_release_with_cancel(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_epoch: u64,
    input: &ReleaseInput,
    workspace: &WorkDir,
    now: Timestamp,
    cancel: CancellationToken,
) -> Result<ReleaseReport, IngestError> {
    ingest_release_fenced(
        pool,
        volume,
        volume_id,
        owner_epoch,
        input,
        workspace,
        now,
        cancel,
        None,
        IngestOptions::default(),
    )
    .await
}

/// Per-ingest behavioural options (ADR-0084).
///
/// Policy that belongs to one installation rather than to the product travels
/// here instead of being hardcoded in the pipeline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestOptions {
    /// Delete excluded (spoken-word) source files from the drop.
    ///
    /// `false` (the default) keeps them in place, which is the project-wide
    /// behaviour; an installation opts in with `MELODEE_SPOKEN_WORD_DELETE=true`.
    pub delete_excluded_content: bool,
}

/// Ingest while fencing every protected effect against a stale job attempt.
///
/// The fence is checked at Track boundaries and again immediately before
/// publication and catalog commit. A worker whose lease was retried cannot add
/// catalog rows or overwrite published state from the stale execution.
///
/// # Errors
/// Same as [`ingest_release_with_cancel`], plus [`IngestError::Fenced`] when the
/// presented ownership epoch is no longer current.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // explicit pipeline stages
pub async fn ingest_release_fenced(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    owner_epoch: u64,
    input: &ReleaseInput,
    workspace: &WorkDir,
    now: Timestamp,
    cancel: CancellationToken,
    fence: Option<&EffectFence>,
    options: IngestOptions,
) -> Result<ReleaseReport, IngestError> {
    if cancel.is_cancelled() {
        return Err(IngestError::Cancelled);
    }
    ensure_fence(fence).await?;
    let started = std::time::Instant::now();
    let discover = StageTimer::start(Stage::Discover);
    reporting::create_operation(
        pool,
        &NewOperation {
            operation: input.operation,
            kind: "ingest",
            source_namespace: &input.source_namespace,
            generation: input.generation,
            discovered_at: now,
        },
    )
    .await?;
    mark(pool, input, Milestone::Discovered, now, fence).await?;
    discover.finish(StageOutcome::Succeeded);

    // ADR-0053: persist the observed intended track count for this source so
    // the completeness report can compare committed memberships against what
    // the source intended.
    let observation_path = input.source_root.display().to_string();
    reporting::record_source_observation(
        pool,
        &observation_path,
        i32::try_from(input.tracks.len()).unwrap_or(i32::MAX),
    )
    .await?;

    let mut effects = CommittedEffects::default();
    let mut reviews: Vec<ReviewOutcome> = Vec::new();
    let mut reports: Vec<TrackReport> = Vec::new();
    let mut any_inspected = false;
    let mut any_published = false;
    let mut any_membership = false;
    let mut any_reuse = false;
    let mut any_rejected = false;

    // Main Artist and Release are resolved lazily: a source whose every Track is
    // rejected or held for review must not leave an empty canonical Release (or a
    // fabricated Artist) behind.
    let mut main_artist: Option<ArtistId> = None;
    let mut release: Option<ReleaseRef> = None;
    // Single-file CUE tracks share one audio image; hash/probe/decode it once
    // and reuse the verified facts for every segment.
    let mut source_cache: std::collections::HashMap<PathBuf, (String, MediaFacts)> =
        std::collections::HashMap::new();

    for track in &input.tracks {
        if cancel.is_cancelled() {
            return Err(IngestError::Cancelled);
        }
        ensure_fence(fence).await?;
        let inspect_timer = StageTimer::start(Stage::Inspect);
        let track_public_id = format!(
            "track {}: {}",
            track.position.get(),
            if track.title.trim().is_empty() {
                "<untitled>"
            } else {
                track.title.as_str()
            }
        );

        // Open the discovered source with O_NOFOLLOW and require the recorded
        // device/inode. A replacement between discovery and parsing is rejected
        // instead of ingesting bytes that were never validated.
        let verified_source = match source::VerifiedSource::open(
            &input.source_root,
            &track.source,
            track.source_identity,
        ) {
            Ok(source) => source,
            Err(error) => {
                let replaced = error.kind() != std::io::ErrorKind::NotFound;
                if replaced {
                    let review = record_review(
                        pool,
                        input,
                        &track_public_id,
                        Some(&track.source),
                        "ingest.source_changed",
                        &[FieldName::TrackTitle.as_str()],
                    )
                    .await?;
                    reviews.push(review);
                }
                inspect_timer.finish(StageOutcome::Rejected);
                any_rejected = true;
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Rejected,
                    track: None,
                    asset_id: None,
                    digest: None,
                    reason: Some(ReasonCode::RequiredFieldMissing),
                });
                continue;
            }
        };
        let source_path = verified_source.path().to_path_buf();
        // Readiness: a zero-byte/missing file is a rejected source observation,
        // not a metadata review case.
        match tokio::fs::metadata(&source_path).await {
            Ok(metadata) if metadata.is_file() && metadata.len() > 0 => {}
            _ => {
                inspect_timer.finish(StageOutcome::Rejected);
                any_rejected = true;
                // ADR-0078: a zero-byte (or otherwise unreadable) regular file is
                // junk, so it is removed instead of lingering in the drop. A
                // missing path has nothing to remove and is reported unchanged.
                // Delete the discovered path, not the `/proc/<pid>/fd` handle the
                // verified source exposes; `discard_junk_source` refuses symlinks,
                // so the handle can never be followed into an unrelated file.
                if track.segment.is_none() && discard_junk_source(&track.source) {
                    crate::store::operations::record_audit(
                        pool,
                        "system",
                        "ingest.junk_source_removed",
                        &track_public_id,
                        &format!("reason=source.empty source={}", track.source.display()),
                    )
                    .await?;
                }
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Rejected,
                    track: None,
                    asset_id: None,
                    digest: None,
                    reason: Some(ReasonCode::RequiredFieldMissing),
                });
                continue;
            }
        }
        mark(pool, input, Milestone::Ready, now, fence).await?;

        // Intentional live material is visibly labelled and therefore a distinct
        // Track identity from the studio recording, even with the same credits.
        let title_features = parse_title_features(&track.title);
        let identity_title = live_identity_title(
            title_features
                .as_ref()
                .map_or(track.title.as_str(), |parts| parts.title.as_str()),
            input.classification,
        );
        // Validate candidate text before touching identity state. An invalid title
        // is a review item, never a truncated value.
        let Some(title_display) = DisplayText::parse(&identity_title).ok() else {
            inspect_timer.finish(StageOutcome::Review);
            let review = record_review(
                pool,
                input,
                &track_public_id,
                Some(&track.source),
                "ingest.track_title_invalid",
                &[FieldName::TrackTitle.as_str()],
            )
            .await?;
            reviews.push(review);
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Review,
                track: None,
                asset_id: None,
                digest: None,
                reason: Some(ReasonCode::RequiredFieldMissing),
            });
            continue;
        };
        let Some(release_title_display) = DisplayText::parse(&input.title).ok() else {
            inspect_timer.finish(StageOutcome::Review);
            let review = record_review(
                pool,
                input,
                &track_public_id,
                Some(&track.source),
                "ingest.release_title_invalid",
                &[FieldName::ReleaseTitle.as_str()],
            )
            .await?;
            reviews.push(review);
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Review,
                track: None,
                asset_id: None,
                digest: None,
                reason: Some(ReasonCode::RequiredFieldMissing),
            });
            continue;
        };

        // Exact-byte identity is one bounded read of the source. A single-file
        // CUE image is hashed/probed once and each segment gets a deterministic
        // segment-qualified source identity so the tracks cannot reuse each
        // other's published asset.
        let cache_key = track.source.clone();
        let (raw_source_digest, facts) = if let Some((raw, facts)) =
            source_cache.get(&cache_key).cloned()
        {
            (raw, facts)
        } else {
            let raw = media::digest_of_task(source_path.clone()).await?;
            let lookup_digest = match track.segment {
                Some(segment) => media::segment_source_digest(&raw, segment),
                None => raw.clone(),
            };
            let owners = catalog::digest_owners(pool, "sha256", &lookup_digest).await?;
            let stored = if owners.is_empty() {
                None
            } else {
                catalog::asset_facts_by_digest(pool, "sha256", &lookup_digest).await?
            };
            let inspected = match stored.as_ref().filter(|facts| facts.is_trustworthy()) {
                Some(stored_facts) => {
                    match media::inspect_task_trusted(source_path.clone(), cancel.clone()).await {
                        // A recorded source-digest match proves these exact inbound
                        // bytes were already verified and decoded; the published
                        // asset's scalar facts are not comparable to the source
                        // file's, so the probe-only facts are sufficient (ADR-0060).
                        Ok(facts)
                            if stored_facts.source_digest_match || stored_facts.matches(&facts) =>
                        {
                            Ok(facts)
                        }
                        Ok(_) | Err(_) => {
                            media::inspect_task(source_path.clone(), cancel.clone()).await
                        }
                    }
                }
                None => media::inspect_task(source_path.clone(), cancel.clone()).await,
            };
            // Verified media facts. This runs before any Artist/Release creation, so
            // an unreadable/non-audio source cannot leave canonical rows behind.
            let facts: MediaFacts = match inspected {
                Ok(facts) => facts,
                Err(_) if cancel.is_cancelled() => return Err(IngestError::Cancelled),
                Err(error) => {
                    inspect_timer.finish(StageOutcome::Rejected);
                    any_rejected = true;
                    let reason = error.reason_code();
                    // ADR-0078: junk source bytes are removed from the drop instead of
                    // opening a review case an operator can never resolve. A shared
                    // CUE image is never deleted from a single track's failure.
                    if is_junk_source_reason(reason) && track.segment.is_none() {
                        let removed = discard_junk_source(&track.source);
                        crate::store::operations::record_audit(
                            pool,
                            "system",
                            "ingest.junk_source_removed",
                            &track_public_id,
                            &format!(
                                "reason={reason} source={} removed={removed}",
                                track.source.display()
                            ),
                        )
                        .await?;
                        reports.push(TrackReport {
                            position: track.position,
                            title: track.title.clone(),
                            action: TrackAction::Rejected,
                            track: None,
                            asset_id: None,
                            digest: None,
                            reason: Some(ReasonCode::AudioInvalid),
                        });
                        continue;
                    }
                    let review = record_review(
                        pool,
                        input,
                        &track_public_id,
                        Some(&track.source),
                        reason,
                        &[FieldName::Audio.as_str()],
                    )
                    .await?;
                    reviews.push(review);
                    reports.push(TrackReport {
                        position: track.position,
                        title: track.title.clone(),
                        action: TrackAction::Review,
                        track: None,
                        asset_id: None,
                        digest: None,
                        reason: Some(ReasonCode::AudioInvalid),
                    });
                    continue;
                }
            };
            source_cache.insert(cache_key, (raw.clone(), facts.clone()));
            (raw, facts)
        };
        let source_digest = match track.segment {
            Some(segment) => media::segment_source_digest(&raw_source_digest, segment),
            None => raw_source_digest.clone(),
        };
        let digest_owners = catalog::digest_owners(pool, "sha256", &source_digest).await?;
        // ADR-0079: spoken-word releases (audiobooks and radio plays) are outside
        // the music catalog. They are skipped without a review case, and the
        // operator's files are left alone: exclusion is a catalog policy, not a
        // judgement that the bytes are junk.
        if is_spoken_word_media(facts.genre.as_deref(), &input.title, &track.title) {
            inspect_timer.finish(StageOutcome::Rejected);
            any_rejected = true;
            // ADR-0084: excluded content is kept by default (project-wide
            // behaviour, ADR-0079); an installation that opts in with
            // MELODEE_SPOKEN_WORD_DELETE=true deletes it so the drop directory can
            // drain. A directory holding only video never reaches this path: the
            // watcher skips it and the janitor refuses to touch video.
            let removed = options.delete_excluded_content
                && track.segment.is_none()
                && discard_junk_source(&track.source);
            let action = if options.delete_excluded_content {
                "ingest.excluded_source_removed"
            } else {
                "ingest.spoken_word_skipped"
            };
            crate::store::operations::record_audit(
                pool,
                "system",
                action,
                &track_public_id,
                &format!(
                    "reason=content.excluded removed={removed} release={} track={} genre={} source={}",
                    input.title,
                    track.title,
                    facts.genre.as_deref().unwrap_or("-"),
                    track.source.display()
                ),
            )
            .await?;
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Rejected,
                track: None,
                asset_id: None,
                digest: None,
                reason: Some(ReasonCode::ContentExcluded),
            });
            continue;
        }
        // Automatic single-file CUE splitting targets one lossless image. A
        // lossy/`MP3` image is reviewed instead of re-encoded or deleted.
        if track.segment.is_some()
            && (!is_lossless_source(&facts.codec)
                || media::plan(&facts) == media::Preparation::Preserve)
        {
            inspect_timer.finish(StageOutcome::Review);
            let review = record_review(
                pool,
                input,
                &track_public_id,
                Some(&track.source),
                "ingest.source_unsupported",
                &[FieldName::Audio.as_str()],
            )
            .await?;
            reviews.push(review);
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Review,
                track: None,
                asset_id: None,
                digest: None,
                reason: Some(ReasonCode::RequiredFieldMissing),
            });
            continue;
        }
        any_inspected = true;
        mark(pool, input, Milestone::Inspected, now, fence).await?;
        inspect_timer.finish(StageOutcome::Succeeded);

        let resolve_timer = StageTimer::start(Stage::Resolve);
        let mut credit_lines = track.credits.clone();
        if let Some(features) = &title_features {
            let kind = credit_lines
                .first()
                .map_or(ArtistKind::Person, |line| line.kind);
            for name in &features.featured {
                credit_lines.push(CreditLine {
                    billing: name.clone(),
                    role: CreditRole::FeaturedArtist,
                    kind,
                });
            }
        }
        // Resolve credits before admission: an unresolved Artist is a missing
        // required credit, not a fabricated one.
        let resolved = match resolve_credits(pool, &credit_lines, &mut effects).await? {
            Ok(credits) => credits,
            Err(reason) => {
                resolve_timer.finish(StageOutcome::Review);
                let review = record_review(
                    pool,
                    input,
                    &track_public_id,
                    Some(&track.source),
                    "ingest.track_credit_unresolved",
                    &[FieldName::TrackCredits.as_str()],
                )
                .await?;
                reviews.push(review);
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Review,
                    track: None,
                    asset_id: None,
                    digest: Some(source_digest),
                    reason: Some(reason),
                });
                continue;
            }
        };

        if main_artist.is_none() {
            main_artist = Some(resolve_main_artist(pool, input, &mut effects).await?);
        }
        let main_artist_id = main_artist.expect("resolved just above");
        let metadata = candidate_metadata(
            &title_display,
            track.position,
            &release_title_display,
            input.year,
            main_artist_id,
            &resolved.track_credits,
        );
        let media_tags = media_tags_for_track(input, track, &facts, title_display.as_str());
        let admission = super::admit_media(&facts, &metadata, &AdmissionPolicy::reference());
        if !admission.publishable {
            resolve_timer.finish(StageOutcome::Review);
            let missing: Vec<&str> = admission
                .missing_fields()
                .into_iter()
                .map(FieldName::as_str)
                .collect();
            let reason = admission
                .blockers
                .first()
                .map_or("ingest.required_field_missing", |blocker| {
                    blocker.reason.as_str()
                });
            // ADR-0078: an `audio_invalid` admission blocker means the bytes
            // cannot be decoded; delete the source rather than queue it forever.
            if is_junk_source_reason(reason) && track.segment.is_none() {
                let removed = discard_junk_source(&track.source);
                crate::store::operations::record_audit(
                    pool,
                    "system",
                    "ingest.junk_source_removed",
                    &track_public_id,
                    &format!(
                        "reason={reason} source={} removed={removed}",
                        track.source.display()
                    ),
                )
                .await?;
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Rejected,
                    track: None,
                    asset_id: None,
                    digest: Some(source_digest),
                    reason: Some(ReasonCode::AudioInvalid),
                });
                continue;
            }
            let review = record_review(
                pool,
                input,
                &track_public_id,
                Some(&track.source),
                reason,
                &missing,
            )
            .await?;
            reviews.push(review);
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Review,
                track: None,
                asset_id: None,
                digest: Some(source_digest),
                reason: Some(ReasonCode::RequiredFieldMissing),
            });
            continue;
        }

        if release.is_none() {
            release = Some(resolve_release(pool, input, main_artist_id, &mut effects).await?);
            mark(pool, input, Milestone::Resolved, now, fence).await?;
            if let Some(release_ref) = release.as_ref() {
                reporting::set_observation_release(pool, &observation_path, release_ref.id).await?;
            }
        }
        let release_ref = release.as_ref().expect("resolved just above");
        let mut membership = MembershipInput {
            release_id: release_ref.id,
            disc: track.disc,
            position: track.position,
            is_addition: track.is_addition,
            append_as_addition: false,
            display_title: track.display_title.as_ref(),
            source_edition: track.source_edition.as_deref(),
        };
        // ADR-0052: a slot already held by a different canonical Track is a
        // variant conflict that enters review, never a hard failure.
        let slot_occupant = ingest_store::membership_occupant(pool, &membership).await?;

        // A digest proves byte identity, not semantic identity. Reuse a Track only
        // when its canonical identity (normalized title + exact primary-Artist
        // set) matches this observation; otherwise the conflicting evidence enters
        // review instead of silently attaching the source to the first owner.
        let mut reviewed_distinct = false;
        let primary_ids = resolved.primary_artist_ids();
        if !digest_owners.is_empty() {
            let identity_key = search_key(&identity_title).ok_or_else(|| {
                IngestError::Store(StoreError::InvalidInput(
                    "track title has no usable search key".to_owned(),
                ))
            })?;
            // ADR-0061: a remaster/reissue-tagged title is the same canonical
            // Track as its clean studio title. The database function is the
            // single source of truth for the vocabulary.
            let canonical_identity_key: String =
                sqlx::query_scalar("SELECT melodee_canonical_track_key($1)")
                    .bind(identity_key.as_str())
                    .fetch_one(pool)
                    .await
                    .map_err(StoreError::Database)?;
            let mut sorted_primary: Vec<i64> =
                primary_ids.iter().map(|artist| artist.raw()).collect();
            sorted_primary.sort_unstable();
            sorted_primary.dedup();
            let compatible: Vec<&catalog::DigestOwner> = digest_owners
                .iter()
                .filter(|owner| {
                    owner.canonical_title_key == canonical_identity_key
                        && owner.primary_artist_ids == sorted_primary
                })
                .collect();
            match compatible.as_slice() {
                [owner] => {
                    // ADR-0052: the slot is held by a different canonical
                    // Track; the variant conflict enters review and the
                    // incumbent membership stays authoritative.
                    if let Some(occupant) = slot_occupant.filter(|occ| *occ != owner.track) {
                        let subsumed = crate::store::review::resolved_distinct_decision(
                            pool,
                            input.operation,
                            &track_public_id,
                            MEMBERSHIP_VARIANT_CONFLICT,
                        )
                        .await?;
                        if subsumed {
                            let occupant_ref = ingest_store::track_ref(pool, occupant).await?;
                            crate::metrics::WORK.record_exact_reuse();
                            effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                            effects.assets_reused = effects.assets_reused.saturating_add(1);
                            any_membership = true;
                            any_reuse = true;
                            resolve_timer.finish(StageOutcome::Succeeded);
                            reports.push(TrackReport {
                                position: track.position,
                                title: track.title.clone(),
                                action: TrackAction::Reused,
                                track: Some(occupant_ref),
                                asset_id: None,
                                digest: Some(source_digest.clone()),
                                reason: None,
                            });
                            continue;
                        }
                        // ADR-0056: the bytes already belong to one canonical
                        // Track with this identity. Committed to this release,
                        // the placement is redundant: quarantine the loser.
                        // Otherwise merge the existing Track as an end addition.
                        let in_release =
                            ingest_store::release_track_ids(pool, release_ref.id).await?;
                        if in_release.contains(&owner.track.raw()) {
                            // F-04: a failed move must not be reported as a
                            // successful "whack". Leave the source in the
                            // watched tree, keep the reviews open and surface a
                            // review case instead of silently losing the file.
                            match quarantine_variant_source_for_track(volume, track) {
                                Ok(moved) => {
                                    close_variant_reviews(pool, volume, &track.source).await?;
                                    let detail = if moved.is_some() {
                                        format!(
                                            "whack: quarantined identical bytes to committed track {}",
                                            owner.track.raw()
                                        )
                                    } else {
                                        format!(
                                            "whack: identical bytes to committed track {} (source outside the watched tree; nothing to quarantine)",
                                            owner.track.raw()
                                        )
                                    };
                                    crate::store::operations::record_variant_resolution(
                                        pool,
                                        &variant_source_rel(volume, &track.source),
                                        &detail,
                                    )
                                    .await?;
                                    reports.push(TrackReport {
                                        position: track.position,
                                        title: track.title.clone(),
                                        action: TrackAction::Rejected,
                                        track: None,
                                        asset_id: None,
                                        digest: Some(source_digest.clone()),
                                        reason: None,
                                    });
                                    resolve_timer.finish(StageOutcome::Succeeded);
                                }
                                Err(error) => {
                                    tracing::warn!(
                                        source = %track.source.display(),
                                        error = %error,
                                        "variant quarantine failed; the losing source stays in the inbound tree"
                                    );
                                    resolve_timer.finish(StageOutcome::Review);
                                    let review = record_review(
                                        pool,
                                        input,
                                        &track_public_id,
                                        Some(&track.source),
                                        "ingest.variant_quarantine_failed",
                                        &[],
                                    )
                                    .await?;
                                    reviews.push(review);
                                    reports.push(TrackReport {
                                        position: track.position,
                                        title: track.title.clone(),
                                        action: TrackAction::Review,
                                        track: None,
                                        asset_id: None,
                                        digest: Some(source_digest.clone()),
                                        reason: Some(ReasonCode::RequiredFieldMissing),
                                    });
                                }
                            }
                            continue;
                        }
                        let addition = variant_addition_membership(release_ref.id, track.disc);
                        let (_, added) = ingest_store::ensure_membership(
                            pool,
                            &addition,
                            owner.track,
                            fence.map(|fence| {
                                let (job, owner_epoch) = fence.attempt();
                                crate::store::ingest::AttemptFence { job, owner_epoch }
                            }),
                        )
                        .await?;
                        if added {
                            effects.memberships_added = effects.memberships_added.saturating_add(1);
                        }
                        // F-02: the ADR-0056 merge reuses the existing canonical
                        // Track and its verified asset. Auto-ingest consumes a
                        // drop only when created + reused accounts for every
                        // audio file, so this effect must be counted.
                        crate::metrics::WORK.record_exact_reuse();
                        effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                        effects.assets_reused = effects.assets_reused.saturating_add(1);
                        any_membership = true;
                        any_reuse = true;
                        close_variant_reviews(pool, volume, &track.source).await?;
                        crate::store::operations::record_variant_resolution(
                            pool,
                            &variant_source_rel(volume, &track.source),
                            &format!(
                                "merge: appended committed track {} as addition",
                                owner.track.raw()
                            ),
                        )
                        .await?;
                        let owner_ref = ingest_store::track_ref(pool, owner.track).await?;
                        reports.push(TrackReport {
                            position: track.position,
                            title: track.title.clone(),
                            action: TrackAction::Reused,
                            track: Some(owner_ref),
                            asset_id: None,
                            digest: Some(source_digest.clone()),
                            reason: None,
                        });
                        resolve_timer.finish(StageOutcome::Succeeded);
                        continue;
                    }

                    // ADR-0018-C08 exact-byte reuse: the verified bytes already
                    // belong to this one compatible canonical Track and the slot
                    // is free or already held by it. Reuse the existing asset
                    // without re-decoding, re-publishing, re-assessing or
                    // fingerprinting. Reporting Published here would both
                    // misstate the action and waste the fast path.
                    let (_, added) = ingest_store::ensure_membership(
                        pool,
                        &membership,
                        owner.track,
                        fence.map(|fence| {
                            let (job, owner_epoch) = fence.attempt();
                            crate::store::ingest::AttemptFence { job, owner_epoch }
                        }),
                    )
                    .await?;
                    if added {
                        effects.memberships_added = effects.memberships_added.saturating_add(1);
                    }
                    crate::metrics::WORK.record_exact_reuse();
                    effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                    effects.assets_reused = effects.assets_reused.saturating_add(1);
                    any_membership = true;
                    any_reuse = true;
                    let owner_ref = ingest_store::track_ref(pool, owner.track).await?;
                    reports.push(TrackReport {
                        position: track.position,
                        title: track.title.clone(),
                        action: TrackAction::Reused,
                        track: Some(owner_ref),
                        asset_id: Some(owner.asset),
                        digest: Some(source_digest.clone()),
                        reason: None,
                    });
                    resolve_timer.finish(StageOutcome::Succeeded);
                    continue;
                }

                [] => {
                    // No compatible owner: the bytes are already registered under
                    // one or more genuinely different semantic identities. An
                    // operator may explicitly resolve the conflict, which accepts
                    // a distinct canonical Track that references the same verified
                    // bytes. Until then the source stays in review; this is the
                    // conflict policy, not ambiguity among compatible candidates.
                    reviewed_distinct = crate::store::review::resolved_distinct_decision(
                        pool,
                        input.operation,
                        &track_public_id,
                        "ingest.identity_conflict",
                    )
                    .await?;
                    if !reviewed_distinct {
                        crate::metrics::WORK.record_conflict_review();
                        resolve_timer.finish(StageOutcome::Review);
                        let review = record_review(
                            pool,
                            input,
                            &track_public_id,
                            Some(&track.source),
                            "ingest.identity_conflict",
                            &[FieldName::TrackTitle.as_str()],
                        )
                        .await?;
                        reviews.push(review);
                        reports.push(TrackReport {
                            position: track.position,
                            title: track.title.clone(),
                            action: TrackAction::Review,
                            track: None,
                            asset_id: None,
                            digest: Some(source_digest),
                            reason: Some(ReasonCode::RequiredFieldMissing),
                        });
                        continue;
                    }
                }
                _ => {
                    // Two or more genuinely compatible Tracks already own these
                    // bytes. There is no evidenced way to choose one without an
                    // explicit review decision.
                    resolve_timer.finish(StageOutcome::Review);
                    let review = record_review(
                        pool,
                        input,
                        &track_public_id,
                        Some(&track.source),
                        "ingest.identity_ambiguous",
                        &[],
                    )
                    .await?;
                    reviews.push(review);
                    reports.push(TrackReport {
                        position: track.position,
                        title: track.title.clone(),
                        action: TrackAction::Review,
                        track: None,
                        asset_id: None,
                        digest: Some(source_digest),
                        reason: Some(ReasonCode::RequiredFieldMissing),
                    });
                    continue;
                }
            }
        }

        // Resolve the canonical Track before publication so an ambiguous case does
        // not leave an orphan object behind.
        let candidates = catalog::track_candidates(pool, &identity_title, &primary_ids).await?;
        let target = if reviewed_distinct {
            Some(TrackTarget::ReviewedDistinct {
                title: &title_display,
                credits: resolved.new_credits(),
            })
        } else {
            match candidates.as_slice() {
                [] => Some(TrackTarget::New {
                    title: &title_display,
                    credits: resolved.new_credits(),
                }),
                [existing] => Some(TrackTarget::Existing(existing.id)),
                _multiple => None,
            }
        };
        let Some(target) = target else {
            resolve_timer.finish(StageOutcome::Review);
            let review = record_review(
                pool,
                input,
                &track_public_id,
                Some(&track.source),
                "ingest.identity_ambiguous",
                &[],
            )
            .await?;
            reviews.push(review);
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Review,
                track: None,
                asset_id: None,
                digest: Some(source_digest),
                reason: Some(ReasonCode::RequiredFieldMissing),
            });
            continue;
        };
        // ADR-0052: check the slot before publication so an undecided variant
        // conflict never orphans a published object.
        let target_track = match &target {
            TrackTarget::Existing(id) => Some(*id),
            _ => None,
        };
        if let Some(occupant) = slot_occupant.filter(|occ| target_track != Some(*occ)) {
            let subsumed = crate::store::review::resolved_distinct_decision(
                pool,
                input.operation,
                &track_public_id,
                MEMBERSHIP_VARIANT_CONFLICT,
            )
            .await?;
            if subsumed {
                let occupant_ref = ingest_store::track_ref(pool, occupant).await?;
                effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                effects.assets_reused = effects.assets_reused.saturating_add(1);
                any_membership = true;
                any_reuse = true;
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Reused,
                    track: Some(occupant_ref),
                    asset_id: None,
                    digest: Some(source_digest.clone()),
                    reason: None,
                });
                resolve_timer.finish(StageOutcome::Succeeded);
                continue;
            }
            // ADR-0056 auto-resolution: identity-first routing. A song the
            // release already commits is compared on audio quality (replace
            // or whack); a song from elsewhere merges as an end addition; a
            // genuinely new song appends and publishes below.
            let release_ids = ingest_store::release_track_ids(pool, release_ref.id).await?;
            let incumbent = candidates
                .iter()
                .map(|candidate| candidate.id)
                .find(|id| release_ids.contains(&id.raw()));
            if let Some(incumbent) = incumbent {
                let incumbent_asset =
                    ingest_store::track_asset_quality(pool, incumbent.raw()).await?;
                let incoming = quality_of(&facts);
                let incumbent_score = incumbent_asset
                    .as_ref()
                    .map_or((0, 0, 0), incumbent_quality);
                let incumbent_ref = ingest_store::track_ref(pool, incumbent).await?;
                // ADR-0059-C04: an active editorial asset lock suppresses every
                // automatic preferred-audio change, even a better arrival.
                if incoming > incumbent_score
                    && crate::store::correction::track_asset_locked(pool, incumbent_ref.public_id)
                        .await?
                {
                    match quarantine_variant_source_for_track(volume, track) {
                        Ok(moved) => {
                            close_variant_reviews(pool, volume, &track.source).await?;
                            let detail = if moved.is_some() {
                                format!(
                                    "whack: track {} asset is editorially locked; better incoming {:?} was not applied",
                                    incumbent.raw(),
                                    incoming
                                )
                            } else {
                                format!(
                                    "whack: track {} asset is editorially locked; better incoming {:?} was not applied (source outside the watched tree; nothing to quarantine)",
                                    incumbent.raw(),
                                    incoming
                                )
                            };
                            crate::store::operations::record_variant_resolution(
                                pool,
                                &variant_source_rel(volume, &track.source),
                                &detail,
                            )
                            .await?;
                            reports.push(TrackReport {
                                position: track.position,
                                title: track.title.clone(),
                                action: TrackAction::Rejected,
                                track: Some(incumbent_ref),
                                asset_id: None,
                                digest: Some(source_digest.clone()),
                                reason: None,
                            });
                            resolve_timer.finish(StageOutcome::Succeeded);
                        }
                        Err(error) => {
                            tracing::warn!(
                                source = %track.source.display(),
                                error = %error,
                                "variant quarantine failed; the losing source stays in the inbound tree"
                            );
                            resolve_timer.finish(StageOutcome::Review);
                            let review = record_review(
                                pool,
                                input,
                                &track_public_id,
                                Some(&track.source),
                                "ingest.variant_quarantine_failed",
                                &[],
                            )
                            .await?;
                            reviews.push(review);
                            reports.push(TrackReport {
                                position: track.position,
                                title: track.title.clone(),
                                action: TrackAction::Review,
                                track: Some(incumbent_ref),
                                asset_id: None,
                                digest: Some(source_digest.clone()),
                                reason: Some(ReasonCode::RequiredFieldMissing),
                            });
                        }
                    }
                    continue;
                }
                if incoming > incumbent_score {
                    // Replace: publish the better file and swap the preferred asset.
                    ensure_fence(fence).await?;
                    let step = media::prepare_and_publish_task_verified_segment(
                        volume.clone(),
                        owner_epoch,
                        source_path.clone(),
                        facts.clone(),
                        raw_source_digest.clone(),
                        workspace.path().to_path_buf(),
                        track.segment,
                        Some(media_tags.clone()),
                    )
                    .await?;
                    let asset = AssetFacts {
                        digest_algorithm: "sha256",
                        content_digest: &step.digest,
                        byte_size: i64::try_from(step.published.byte_size).unwrap_or(i64::MAX),
                        media_format: format_of(&step.published_facts).as_str(),
                        sample_rate_hz: step
                            .published_facts
                            .sample_rate_hz
                            .and_then(|value| i32::try_from(value).ok()),
                        channel_count: step.published_facts.channel_count.map(i16::from),
                        duration_ms: Some(
                            i64::try_from(step.published_facts.duration_ms).unwrap_or(i64::MAX),
                        ),
                        bitrate_kbps: step
                            .published_facts
                            .bitrate_kbps
                            .and_then(|value| i16::try_from(value).ok()),
                        source_lineage: Some(quality_lineage(&step).as_str()),
                    };
                    let location = LocationInput {
                        volume_id,
                        relative_path: &step.published.relative_path,
                        byte_size: i64::try_from(step.published.byte_size).unwrap_or(i64::MAX),
                        generation: 1,
                        owner_epoch: i64::try_from(owner_epoch).unwrap_or(i64::MAX),
                    };
                    let swap_fence = fence.map(|fence| {
                        let (job, owner_epoch) = fence.attempt();
                        ingest_store::AttemptFence { job, owner_epoch }
                    });
                    let (swapped_asset_id, created_asset) = ingest_store::swap_preferred_asset(
                        pool,
                        incumbent.raw(),
                        &asset,
                        &location,
                        Some(source_digest.as_str()),
                        swap_fence,
                    )
                    .await?;
                    // F-03: the post-swap records must match a first
                    // publication. Without them the new preferred asset has no
                    // MQS assessment and no fingerprint evidence.
                    let quality_policy = QualityPolicy::reference();
                    let metadata_assessment =
                        assess_metadata(&metadata_score_inputs(&metadata), &quality_policy);
                    let audio_assessment =
                        assess_audio(&quality_audio_facts(&step), &quality_policy);
                    let combined = combined_display_score(
                        &metadata_assessment,
                        &audio_assessment,
                        &quality_policy,
                    );
                    let attempt_fence = fence.map(|fence| {
                        let (job, owner_epoch) = fence.attempt();
                        crate::store::jobs::AttemptFence::new(job, owner_epoch)
                    });
                    let post_commit_owned = match crate::store::quality::record(
                        pool,
                        incumbent_ref.public_id,
                        swapped_asset_id,
                        &metadata_assessment,
                        &audio_assessment,
                        combined,
                        &quality_policy,
                        now,
                        attempt_fence,
                    )
                    .await
                    {
                        Ok(_) => true,
                        Err(StoreError::StaleAttempt) => false,
                        Err(error) => return Err(IngestError::Store(error)),
                    };
                    if post_commit_owned {
                        record_fingerprint_evidence(
                            pool,
                            volume,
                            owner_epoch,
                            swapped_asset_id,
                            &step.fingerprint_path,
                            cancel.clone(),
                            attempt_fence,
                        )
                        .await;
                        mark(pool, input, Milestone::Published, now, fence).await?;
                    }
                    close_variant_reviews(pool, volume, &track.source).await?;
                    crate::store::operations::record_variant_resolution(
                        pool,
                        &variant_source_rel(volume, &track.source),
                        &format!(
                            "replace: track {} now plays higher-quality audio {:?}",
                            incumbent.raw(),
                            incoming
                        ),
                    )
                    .await?;
                    // F-02: the canonical Track and its asset are reused even
                    // though a new published object was created.
                    effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                    if created_asset {
                        effects.assets_created = effects.assets_created.saturating_add(1);
                    } else {
                        effects.assets_reused = effects.assets_reused.saturating_add(1);
                        any_reuse = true;
                    }
                    any_published = true;
                    any_membership = true;
                    reports.push(TrackReport {
                        position: track.position,
                        title: track.title.clone(),
                        action: TrackAction::Published,
                        track: Some(incumbent_ref),
                        asset_id: Some(swapped_asset_id),
                        digest: Some(source_digest.clone()),
                        reason: None,
                    });
                    resolve_timer.finish(StageOutcome::Succeeded);
                    continue;
                }
                // Incumbent wins: quarantine the weaker duplicate.
                match quarantine_variant_source_for_track(volume, track) {
                    Ok(moved) => {
                        close_variant_reviews(pool, volume, &track.source).await?;
                        let detail = if moved.is_some() {
                            format!(
                                "whack: quarantined weaker duplicate; incumbent track {} quality >= incoming {:?}",
                                incumbent.raw(),
                                incoming
                            )
                        } else {
                            format!(
                                "whack: incumbent track {} quality >= incoming {:?} (source outside the watched tree; nothing to quarantine)",
                                incumbent.raw(),
                                incoming
                            )
                        };
                        crate::store::operations::record_variant_resolution(
                            pool,
                            &variant_source_rel(volume, &track.source),
                            &detail,
                        )
                        .await?;
                        reports.push(TrackReport {
                            position: track.position,
                            title: track.title.clone(),
                            action: TrackAction::Rejected,
                            track: None,
                            asset_id: None,
                            digest: Some(source_digest.clone()),
                            reason: None,
                        });
                        resolve_timer.finish(StageOutcome::Succeeded);
                    }
                    Err(error) => {
                        tracing::warn!(
                            source = %track.source.display(),
                            error = %error,
                            "variant quarantine failed; the losing source stays in the inbound tree"
                        );
                        resolve_timer.finish(StageOutcome::Review);
                        let review = record_review(
                            pool,
                            input,
                            &track_public_id,
                            Some(&track.source),
                            "ingest.variant_quarantine_failed",
                            &[],
                        )
                        .await?;
                        reviews.push(review);
                        reports.push(TrackReport {
                            position: track.position,
                            title: track.title.clone(),
                            action: TrackAction::Review,
                            track: None,
                            asset_id: None,
                            digest: Some(source_digest.clone()),
                            reason: Some(ReasonCode::RequiredFieldMissing),
                        });
                    }
                }
                continue;
            }
            if candidates.len() == 1 {
                // Same song committed to another release: merge it into this
                // release as an end addition, reusing the canonical Track.
                let addition = variant_addition_membership(release_ref.id, track.disc);
                let (_, added) = ingest_store::ensure_membership(
                    pool,
                    &addition,
                    candidates[0].id,
                    fence.map(|fence| {
                        let (job, owner_epoch) = fence.attempt();
                        crate::store::ingest::AttemptFence { job, owner_epoch }
                    }),
                )
                .await?;
                if added {
                    effects.memberships_added = effects.memberships_added.saturating_add(1);
                }
                // F-02: merging reuses the canonical Track. Count it so the
                // auto-ingest drop-completeness check can consume the source.
                effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                any_reuse = true;
                close_variant_reviews(pool, volume, &track.source).await?;
                crate::store::operations::record_variant_resolution(
                    pool,
                    &variant_source_rel(volume, &track.source),
                    &format!(
                        "merge: appended existing track {} as addition",
                        candidates[0].id.raw()
                    ),
                )
                .await?;
                let merged_ref = ingest_store::track_ref(pool, candidates[0].id).await?;
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Reused,
                    track: Some(merged_ref),
                    asset_id: None,
                    digest: Some(source_digest.clone()),
                    reason: None,
                });
                resolve_timer.finish(StageOutcome::Succeeded);
                continue;
            }
            // Genuinely new song: append at the end of the release as an
            // addition and publish below.
            let addition = variant_addition_membership(release_ref.id, track.disc);
            membership = addition;
        }

        // ADR-0059: a higher-quality arrival for an existing Track at its own
        // slot must upgrade the preferred asset, not silently keep the incumbent
        // through `adopt_if_unset`. Equal or lower quality reuses the incumbent
        // and publishes nothing. This block only sees non-identical bytes: the
        // exact-byte fast path above already returned.
        if let TrackTarget::Existing(existing) = &target
            && (slot_occupant.is_none() || slot_occupant == Some(*existing))
        {
            let incumbent_asset = ingest_store::track_asset_quality(pool, existing.raw()).await?;
            let incoming = quality_of(&facts);
            let incumbent_score = incumbent_asset
                .as_ref()
                .map_or((0, 0, 0), incumbent_quality);
            let existing_ref = ingest_store::track_ref(pool, *existing).await?;
            // ADR-0059-C04: an active editorial asset lock suppresses the
            // automatic upgrade. The incumbent is kept and the attempt is
            // audited instead of silently ignored.
            let locked =
                crate::store::correction::track_asset_locked(pool, existing_ref.public_id).await?;
            let attempt_fence = fence.map(|fence| {
                let (job, owner_epoch) = fence.attempt();
                crate::store::jobs::AttemptFence::new(job, owner_epoch)
            });
            if locked && incoming > incumbent_score {
                crate::store::operations::record_variant_resolution(
                    pool,
                    &existing_ref.public_id.as_uuid().to_string(),
                    &format!(
                        "upgrade skipped: active asset lock; incoming {incoming:?} > incumbent {incumbent_score:?}"
                    ),
                )
                .await?;
            }
            if incoming > incumbent_score && !locked {
                ensure_fence(fence).await?;
                let step = media::prepare_and_publish_task_verified_segment(
                    volume.clone(),
                    owner_epoch,
                    source_path.clone(),
                    facts.clone(),
                    raw_source_digest.clone(),
                    workspace.path().to_path_buf(),
                    track.segment,
                    Some(media_tags.clone()),
                )
                .await?;
                let asset = AssetFacts {
                    digest_algorithm: "sha256",
                    content_digest: &step.digest,
                    byte_size: i64::try_from(step.published.byte_size).unwrap_or(i64::MAX),
                    media_format: format_of(&step.published_facts).as_str(),
                    sample_rate_hz: step
                        .published_facts
                        .sample_rate_hz
                        .and_then(|value| i32::try_from(value).ok()),
                    channel_count: step.published_facts.channel_count.map(i16::from),
                    duration_ms: Some(
                        i64::try_from(step.published_facts.duration_ms).unwrap_or(i64::MAX),
                    ),
                    bitrate_kbps: step
                        .published_facts
                        .bitrate_kbps
                        .and_then(|value| i16::try_from(value).ok()),
                    source_lineage: Some(quality_lineage(&step).as_str()),
                };
                let location = LocationInput {
                    volume_id,
                    relative_path: &step.published.relative_path,
                    byte_size: i64::try_from(step.published.byte_size).unwrap_or(i64::MAX),
                    generation: 1,
                    owner_epoch: i64::try_from(owner_epoch).unwrap_or(i64::MAX),
                };
                let swap_fence = fence.map(|fence| {
                    let (job, owner_epoch) = fence.attempt();
                    ingest_store::AttemptFence { job, owner_epoch }
                });
                let (swapped_asset_id, created_asset) = ingest_store::swap_preferred_asset(
                    pool,
                    existing.raw(),
                    &asset,
                    &location,
                    Some(source_digest.as_str()),
                    swap_fence,
                )
                .await?;
                let quality_policy = QualityPolicy::reference();
                let metadata_assessment =
                    assess_metadata(&metadata_score_inputs(&metadata), &quality_policy);
                let audio_assessment = assess_audio(&quality_audio_facts(&step), &quality_policy);
                let combined = combined_display_score(
                    &metadata_assessment,
                    &audio_assessment,
                    &quality_policy,
                );
                let post_commit_owned = match crate::store::quality::record(
                    pool,
                    existing_ref.public_id,
                    swapped_asset_id,
                    &metadata_assessment,
                    &audio_assessment,
                    combined,
                    &quality_policy,
                    now,
                    attempt_fence,
                )
                .await
                {
                    Ok(_) => true,
                    Err(StoreError::StaleAttempt) => false,
                    Err(error) => return Err(IngestError::Store(error)),
                };
                if post_commit_owned {
                    record_fingerprint_evidence(
                        pool,
                        volume,
                        owner_epoch,
                        swapped_asset_id,
                        &step.fingerprint_path,
                        cancel.clone(),
                        attempt_fence,
                    )
                    .await;
                    mark(pool, input, Milestone::Published, now, fence).await?;
                }
                let (_, added) = ingest_store::ensure_membership(
                    pool,
                    &membership,
                    *existing,
                    fence.map(|fence| {
                        let (job, owner_epoch) = fence.attempt();
                        crate::store::ingest::AttemptFence { job, owner_epoch }
                    }),
                )
                .await?;
                if added {
                    effects.memberships_added = effects.memberships_added.saturating_add(1);
                }
                let old_asset = incumbent_asset.as_ref().map_or_else(
                    || "none".to_owned(),
                    |quality| quality.asset_id.raw().to_string(),
                );
                crate::store::operations::record_audio_upgrade(
                    pool,
                    &existing_ref.public_id.as_uuid().to_string(),
                    &format!(
                        "same-slot upgrade: track {} audio {:?} -> {:?}; asset {} -> {}",
                        existing_ref.id.raw(),
                        incumbent_score,
                        incoming,
                        old_asset,
                        swapped_asset_id.raw()
                    ),
                )
                .await?;
                effects.tracks_reused = effects.tracks_reused.saturating_add(1);
                if created_asset {
                    effects.assets_created = effects.assets_created.saturating_add(1);
                } else {
                    effects.assets_reused = effects.assets_reused.saturating_add(1);
                    any_reuse = true;
                }
                any_published = true;
                any_membership = true;
                reports.push(TrackReport {
                    position: track.position,
                    title: track.title.clone(),
                    action: TrackAction::Published,
                    track: Some(existing_ref),
                    asset_id: Some(swapped_asset_id),
                    digest: Some(source_digest.clone()),
                    reason: None,
                });
                resolve_timer.finish(StageOutcome::Succeeded);
                continue;
            }

            // Equal or lower quality: keep the incumbent and do not publish a
            // redundant object. Ensure the membership only when the slot is free.
            let (_, added) = ingest_store::ensure_membership(
                pool,
                &membership,
                *existing,
                fence.map(|fence| {
                    let (job, owner_epoch) = fence.attempt();
                    crate::store::ingest::AttemptFence { job, owner_epoch }
                }),
            )
            .await?;
            if added {
                effects.memberships_added = effects.memberships_added.saturating_add(1);
            }
            effects.tracks_reused = effects.tracks_reused.saturating_add(1);
            effects.assets_reused = effects.assets_reused.saturating_add(1);
            any_membership = true;
            any_reuse = true;
            reports.push(TrackReport {
                position: track.position,
                title: track.title.clone(),
                action: TrackAction::Reused,
                track: Some(existing_ref),
                asset_id: incumbent_asset.as_ref().map(|quality| quality.asset_id),
                digest: Some(source_digest.clone()),
                reason: None,
            });
            resolve_timer.finish(StageOutcome::Succeeded);
            continue;
        }

        resolve_timer.finish(StageOutcome::Succeeded);

        let publish_timer = StageTimer::start(Stage::Publish);
        // Fence immediately before publication: stale bytes must not be placed
        // into the library after a retry owns the job.
        ensure_fence(fence).await?;
        let step: MediaStep = media::prepare_and_publish_task_verified_segment(
            volume.clone(),
            owner_epoch,
            source_path.clone(),
            facts.clone(),
            raw_source_digest.clone(),
            workspace.path().to_path_buf(),
            track.segment,
            Some(media_tags.clone()),
        )
        .await?;
        let asset = AssetFacts {
            digest_algorithm: "sha256",
            content_digest: &step.digest,
            byte_size: i64::try_from(step.published.byte_size).unwrap_or(i64::MAX),
            media_format: format_of(&step.published_facts).as_str(),
            sample_rate_hz: step
                .published_facts
                .sample_rate_hz
                .and_then(|value| i32::try_from(value).ok()),
            channel_count: step.published_facts.channel_count.map(i16::from),
            duration_ms: Some(i64::try_from(step.published_facts.duration_ms).unwrap_or(i64::MAX)),
            bitrate_kbps: step
                .published_facts
                .bitrate_kbps
                .and_then(|value| i16::try_from(value).ok()),
            source_lineage: Some(quality_lineage(&step).as_str()),
        };
        let location = LocationInput {
            volume_id,
            relative_path: &step.published.relative_path,
            byte_size: i64::try_from(step.published.byte_size).unwrap_or(i64::MAX),
            generation: 1,
            owner_epoch: i64::try_from(owner_epoch).unwrap_or(i64::MAX),
        };
        // Fence again before the catalog commit boundary. Publication is already
        // staged/atomic; a reclaimed orphan object is deterministic.
        ensure_fence(fence).await?;
        let committed = ingest_store::commit_track(
            pool,
            &CommitTrackInput {
                target,
                asset,
                location,
                membership,
                source_digest: Some(source_digest.as_str()),
                adopt_if_unset: true,
                attempt: fence.map(|fence| {
                    let (job, owner_epoch) = fence.attempt();
                    crate::store::ingest::AttemptFence { job, owner_epoch }
                }),
            },
        )
        .await?;
        // Evidence link for the administrative queue: an open review for this
        // exact source now names the Track (and Release) it concerns. A linking
        // failure is observational and never fails the committed ingest.
        if let Err(error) = review::link_open_to_track(
            pool,
            input.operation,
            input.generation,
            &track.source.to_string_lossy(),
            committed.track.id().raw(),
            release_ref.id.raw(),
        )
        .await
        {
            tracing::warn!(%error, "review evidence link was not recorded");
        }
        // Post-commit catalog effects must not be produced by an attempt whose
        // lease has been superseded. Each effect is fenced in its own transaction
        // at the write boundary, so a check cannot pass and then race a retry.
        let attempt_fence = fence.map(|fence| {
            let (job, owner_epoch) = fence.attempt();
            crate::store::jobs::AttemptFence::new(job, owner_epoch)
        });
        let mut post_commit_owned;
        // Persist the deterministic assessment used for this committed Track.
        // An unknown audio lineage yields an unknown AQS rather than zero.
        let quality_policy = QualityPolicy::reference();
        let metadata_assessment =
            assess_metadata(&metadata_score_inputs(&metadata), &quality_policy);
        let audio_assessment = assess_audio(&quality_audio_facts(&step), &quality_policy);
        let combined =
            combined_display_score(&metadata_assessment, &audio_assessment, &quality_policy);
        match crate::store::quality::record(
            pool,
            committed.track.public_id(),
            committed.asset_id,
            &metadata_assessment,
            &audio_assessment,
            combined,
            &quality_policy,
            now,
            attempt_fence,
        )
        .await
        {
            Ok(_) => post_commit_owned = true,
            Err(StoreError::StaleAttempt) => post_commit_owned = false,
            Err(error) => return Err(IngestError::Store(error)),
        }
        if post_commit_owned {
            // Canonical genre assignment is evidence-driven and bounded: unknown
            // tag text becomes `Other`, never a new canonical genre.
            if let Some(observed) = facts.genre.as_deref() {
                match crate::store::listener::assign_observed_genres(
                    pool,
                    committed.track.id(),
                    observed,
                    "tag",
                    attempt_fence,
                )
                .await
                {
                    Ok(_) => {}
                    Err(StoreError::StaleAttempt) => post_commit_owned = false,
                    Err(error) => return Err(IngestError::Store(error)),
                }
            }
        }
        publish_timer.finish(if post_commit_owned {
            StageOutcome::Succeeded
        } else {
            StageOutcome::Failed
        });
        any_published = true;
        any_membership = true;
        if post_commit_owned {
            mark(pool, input, Milestone::Published, now, fence).await?;
        }

        if committed.created_track {
            effects.tracks_created = effects.tracks_created.saturating_add(1);
        } else {
            effects.tracks_reused = effects.tracks_reused.saturating_add(1);
            any_reuse = true;
        }
        if committed.created_asset {
            effects.assets_created = effects.assets_created.saturating_add(1);
        } else {
            effects.assets_reused = effects.assets_reused.saturating_add(1);
        }
        if committed.membership_added {
            effects.memberships_added = effects.memberships_added.saturating_add(1);
        }

        // Fingerprint evidence is best-effort: it never blocks publication of
        // already-admitted audio, and a short input may legitimately produce none.
        record_fingerprint_evidence(
            pool,
            volume,
            owner_epoch,
            committed.asset_id,
            &step.fingerprint_path,
            cancel.clone(),
            attempt_fence,
        )
        .await;

        reports.push(TrackReport {
            position: track.position,
            title: track.title.clone(),
            action: TrackAction::Published,
            track: Some(TrackRef {
                id: committed.track.id(),
                public_id: committed.track.public_id(),
                title: committed.track.title().as_str().to_owned(),
            }),
            asset_id: Some(committed.asset_id),
            digest: Some(step.digest),
            reason: None,
        });
    }

    let terminal = if !reviews.is_empty() {
        TerminalOutcome::ReviewRequired
    } else if any_rejected && !any_published && !any_reuse {
        TerminalOutcome::Rejected
    } else if effects.assets_created > 0 {
        TerminalOutcome::NewPublication
    } else if effects.memberships_added > 0 || effects.tracks_created > 0 {
        TerminalOutcome::CatalogOnlyImprovement
    } else {
        TerminalOutcome::EquivalentReused
    };
    let audio = if effects.assets_created > 0 {
        AudioDisposition::NewAsset
    } else if effects.assets_reused > 0 {
        AudioDisposition::ReusedAsset
    } else {
        AudioDisposition::NotRequired
    };
    let membership = if effects.memberships_added > 0 {
        MembershipAction::Added
    } else if any_membership {
        MembershipAction::AlreadyPresent
    } else {
        MembershipAction::NotApplicable
    };
    let outcome = IngestionOutcome {
        terminal,
        audio,
        membership,
        metadata: MetadataEffect::Unchanged,
        reason: (terminal == TerminalOutcome::Rejected).then_some(ReasonCode::RequiredFieldMissing),
        effects,
    };

    // Bounded stage metrics: no per-request database rows and no unbounded labels.
    if any_inspected {
        INGESTION.count(Stage::Inspect, StageOutcome::Succeeded);
    }
    INGESTION.count(
        Stage::Resolve,
        if reviews.is_empty() {
            StageOutcome::Succeeded
        } else {
            StageOutcome::Review
        },
    );
    INGESTION.count(
        Stage::Publish,
        if any_published {
            StageOutcome::Succeeded
        } else {
            StageOutcome::Rejected
        },
    );

    Ok(ReleaseReport {
        release,
        tracks: reports,
        effects,
        reviews,
        outcome,
        elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

async fn ensure_fence(fence: Option<&EffectFence>) -> Result<(), IngestError> {
    match fence {
        Some(fence) if !fence.is_current().await? => Err(IngestError::Fenced),
        _ => Ok(()),
    }
}

async fn mark(
    pool: &PgPool,
    input: &ReleaseInput,
    milestone: Milestone,
    at: Timestamp,
    fence: Option<&EffectFence>,
) -> Result<(), StoreError> {
    if let Some(fence) = fence {
        let (job, owner_epoch) = fence.attempt();
        reporting::record_milestone_fenced(
            pool,
            input.operation,
            input.generation,
            milestone,
            at,
            crate::store::jobs::AttemptFence::new(job, owner_epoch),
        )
        .await?;
    } else {
        reporting::record_milestone(pool, input.operation, input.generation, milestone, at).await?;
    }
    Ok(())
}

/// Build the admission candidate from validated inputs.
///
/// Any invalid title/release title yields `None` so the caller routes the Track to
/// review with the specific missing field rather than publishing a truncated value.
fn candidate_metadata(
    title: &DisplayText,
    position: TrackNumber,
    release_title: &DisplayText,
    year: ReleaseYear,
    main_artist: ArtistId,
    credits: &TrackCredits,
) -> CandidateMetadata {
    CandidateMetadata {
        title: Some(title.clone()),
        track_number: Some(position),
        release_title: Some(release_title.clone()),
        release_year: Some(year),
        main_artist: Some(main_artist),
        credits: credits.clone(),
        contradictory_fields: Vec::new(),
    }
}

async fn resolve_main_artist(
    pool: &PgPool,
    input: &ReleaseInput,
    effects: &mut CommittedEffects,
) -> Result<ArtistId, IngestError> {
    match &input.main_artist {
        MainArtistInput::VariousArtists => {
            Ok(catalog::system_artist(pool, "various_artists").await?.id())
        }
        MainArtistInput::Billing { name, kind } => {
            match catalog::resolve_or_create_artist_scoped(
                pool,
                *kind,
                name,
                None,
                Some("ingestion"),
            )
            .await?
            {
                ArtistResolution::Created(artist) => {
                    effects.artists_created = effects.artists_created.saturating_add(1);
                    Ok(artist.id())
                }
                ArtistResolution::Reused(artist) => Ok(artist.id()),
                ArtistResolution::Ambiguous { candidates, .. } => Err(IngestError::Ambiguous {
                    scope: "release main Artist",
                    candidates: candidates.len(),
                }),
            }
        }
    }
}

async fn resolve_release(
    pool: &PgPool,
    input: &ReleaseInput,
    main_artist: ArtistId,
    effects: &mut CommittedEffects,
) -> Result<ReleaseRef, IngestError> {
    match catalog::resolve_or_create_release(
        pool,
        &catalog::NewRelease {
            title: &input.title,
            kind: input.kind,
            classification: input.classification,
            main_artist_id: main_artist,
            year: input.year,
        },
    )
    .await?
    {
        ReleaseResolution::Resolved(release) => {
            if release.created {
                effects.releases_created = effects.releases_created.saturating_add(1);
            }
            Ok(release)
        }
        ReleaseResolution::Ambiguous { candidates } => Err(IngestError::Ambiguous {
            scope: "Release title/Artist/kind",
            candidates: candidates.len(),
        }),
    }
}

struct ResolvedCredits {
    track_credits: TrackCredits,
    rows: Vec<ResolvedRow>,
}

struct ResolvedRow {
    artist_id: ArtistId,
    role: CreditRole,
    position: CreditPosition,
    billing: DisplayText,
}

impl ResolvedCredits {
    /// Primary Artists only: canonical Track identity is a title + exact primary
    /// Artist set. A shared featured credit is not identity evidence.
    fn primary_artist_ids(&self) -> Vec<ArtistId> {
        let mut seen = std::collections::HashSet::new();
        let mut artists = Vec::new();
        for row in &self.rows {
            if row.role == CreditRole::PrimaryArtist && seen.insert(row.artist_id) {
                artists.push(row.artist_id);
            }
        }
        artists
    }

    fn new_credits(&self) -> Vec<NewTrackCredit<'_>> {
        self.rows
            .iter()
            .map(|row| NewTrackCredit {
                artist_id: row.artist_id,
                role: row.role,
                position: row.position,
                billing: Some(&row.billing),
            })
            .collect()
    }
}

async fn resolve_credits(
    pool: &PgPool,
    lines: &[CreditLine],
    effects: &mut CommittedEffects,
) -> Result<Result<ResolvedCredits, ReasonCode>, StoreError> {
    let mut rows: Vec<ResolvedRow> = Vec::new();
    let mut seen: std::collections::HashSet<(String, CreditRole)> =
        std::collections::HashSet::new();
    for line in lines {
        let parts = parse_billing(&line.billing);
        let billing = DisplayText::parse(&line.billing).ok();
        let mut names: Vec<(&str, CreditRole)> = Vec::new();
        if let Some(primary) = parts.primary.as_deref() {
            names.push((primary, line.role));
        }
        for featured in &parts.featured {
            names.push((featured.as_str(), CreditRole::FeaturedArtist));
        }
        if names.is_empty() {
            return Ok(Err(ReasonCode::RequiredFieldMissing));
        }
        for (name, role) in names {
            if !seen.insert((name.trim().to_lowercase(), role)) {
                continue;
            }
            let resolved = match catalog::resolve_or_create_artist_scoped(
                pool,
                line.kind,
                name,
                None,
                Some("ingestion"),
            )
            .await?
            {
                ArtistResolution::Created(artist) => {
                    effects.artists_created = effects.artists_created.saturating_add(1);
                    artist.id()
                }
                ArtistResolution::Reused(artist) => artist.id(),
                ArtistResolution::Ambiguous { .. } => {
                    return Ok(Err(ReasonCode::RequiredFieldMissing));
                }
            };
            let Some(billing) = billing.clone() else {
                return Ok(Err(ReasonCode::RequiredFieldMissing));
            };
            let position = rows
                .iter()
                .filter(|row| row.role == role)
                .count()
                .saturating_add(1);
            let Ok(position) = u16::try_from(position).map(CreditPosition::new) else {
                return Ok(Err(ReasonCode::RequiredFieldMissing));
            };
            let Ok(position) = position else {
                return Ok(Err(ReasonCode::RequiredFieldMissing));
            };
            rows.push(ResolvedRow {
                artist_id: resolved,
                role,
                position,
                billing,
            });
        }
    }
    let track_credits = TrackCredits::new(
        rows.iter()
            .map(|row| {
                TrackCredit::new(
                    row.artist_id,
                    row.role,
                    row.position,
                    Some(row.billing.clone()),
                )
            })
            .collect(),
    );
    let Ok(track_credits) = track_credits else {
        return Ok(Err(ReasonCode::RequiredFieldMissing));
    };
    if !track_credits.has_performance_credit() {
        return Ok(Err(ReasonCode::RequiredFieldMissing));
    }
    Ok(Ok(ResolvedCredits {
        track_credits,
        rows,
    }))
}

async fn record_review(
    pool: &PgPool,
    input: &ReleaseInput,
    subject: &str,
    source: Option<&std::path::Path>,
    reason: &str,
    missing_fields: &[&str],
) -> Result<ReviewOutcome, StoreError> {
    let source_text = source
        .map(|path| path.to_string_lossy().to_string())
        .filter(|value| !value.is_empty());
    review::record_review(
        pool,
        &NewReview {
            operation: input.operation,
            generation: input.generation,
            subject,
            source_path: source_text.as_deref(),
            reason_code: reason,
            missing_fields,
        },
    )
    .await?;
    Ok(ReviewOutcome {
        subject: subject.to_owned(),
        reason: reason.to_owned(),
        missing_fields: missing_fields
            .iter()
            .map(|field| (*field).to_owned())
            .collect(),
    })
}

async fn record_fingerprint_evidence(
    pool: &PgPool,
    volume: &Volume,
    owner_epoch: u64,
    asset: melodee_domain::MediaAssetId,
    source: &std::path::Path,
    cancel: CancellationToken,
    attempt: Option<crate::store::jobs::AttemptFence>,
) {
    let source = source.to_path_buf();
    let capture_cancel = cancel.clone();
    let evidence = match tokio::task::spawn_blocking(move || {
        fingerprint::capture_with_cancel(&source, &|| capture_cancel.is_cancelled())
    })
    .await
    {
        Ok(Ok(evidence)) => evidence,
        Ok(Err(error)) => {
            tracing::warn!(
                asset = asset.raw(),
                reason = error.reason_code(),
                "audio fingerprint evidence unavailable; publication is unaffected"
            );
            return;
        }
        Err(error) => {
            tracing::warn!(
                asset = asset.raw(),
                reason = %error,
                "audio fingerprint task failed; publication is unaffected"
            );
            return;
        }
    };
    if let Some(fence) = attempt
        && !fence.is_current(pool).await.unwrap_or(false)
    {
        tracing::warn!(
            asset = asset.raw(),
            "fingerprint evidence skipped: the attempt no longer owns the job"
        );
        return;
    }
    let publish_volume = volume.clone();
    let payload_digest = evidence.payload_digest.clone();
    let payload = evidence.payload.clone();
    let published = match tokio::task::spawn_blocking(move || {
        publish_volume.publish_auxiliary(
            owner_epoch,
            fingerprint::AudioFingerprint::STORAGE_CATEGORY,
            fingerprint::AudioFingerprint::STORAGE_EXTENSION,
            &payload_digest,
            payload.as_bytes(),
        )
    })
    .await
    {
        Ok(Ok(published)) => published,
        Ok(Err(error)) => {
            tracing::warn!(
                asset = asset.raw(),
                reason = error.reason_code(),
                "fingerprint payload publication failed"
            );
            return;
        }
        Err(error) => {
            tracing::warn!(
                asset = asset.raw(),
                reason = %error,
                "fingerprint publication task failed"
            );
            return;
        }
    };
    let evidence_input = fingerprint_store::NewFingerprint {
        media_asset_id: asset,
        algorithm: fingerprint::ALGORITHM,
        algorithm_version: &evidence.algorithm_version,
        duration_ms: i64::try_from(evidence.duration_ms).unwrap_or(i64::MAX),
        payload_digest: &evidence.payload_digest,
        payload_relative_path: &published.relative_path,
        payload_byte_size: i64::try_from(evidence.payload_byte_size).unwrap_or(i64::MAX),
    };
    let recorded = if let Some(fence) = attempt {
        fingerprint_store::record_fingerprint_fenced(pool, &evidence_input, fence).await
    } else {
        fingerprint_store::record_fingerprint(pool, &evidence_input).await
    };
    match recorded {
        Ok(RecordOutcome::Recorded(_) | RecordOutcome::AlreadyRecorded(_)) => {}
        Err(StoreError::StaleAttempt) => tracing::warn!(
            asset = asset.raw(),
            "fingerprint evidence skipped: the attempt no longer owns the job"
        ),
        Err(error) => tracing::warn!(
            asset = asset.raw(),
            reason = error.reason_code(),
            "fingerprint evidence record failed"
        ),
    }
}

fn metadata_score_inputs(metadata: &CandidateMetadata) -> Vec<FieldScoreInput> {
    let mut inputs = Vec::new();
    let present = |group: ScoreGroup| FieldScoreInput {
        group,
        trust: TrustLevel::ConsistentSource,
        source: None,
        conflict: false,
    };
    if metadata.title.is_some() {
        inputs.push(present(ScoreGroup::TrackTitle));
    }
    if metadata.credits.has_performance_credit() {
        inputs.push(present(ScoreGroup::TrackCredits));
    }
    if metadata.release_title.is_some() {
        inputs.push(present(ScoreGroup::ReleaseTitle));
    }
    if metadata.main_artist.is_some() {
        inputs.push(present(ScoreGroup::MainArtist));
    }
    if metadata.release_year.is_some() {
        inputs.push(present(ScoreGroup::ReleaseYear));
    }
    if metadata.track_number.is_some() {
        inputs.push(present(ScoreGroup::TrackNumber));
    }
    inputs
}

/// Markers that identify spoken-word content (audiobooks, radio plays) rather
/// than music (ADR-0079). Matched case-insensitively against the release title,
/// the track title and the observed genre tag.
///
/// These are deliberately explicit words a publisher or ripper puts in the name.
/// Duration is never used: an ambient or DJ-mix track can legitimately run an
/// hour, while a spoken chapter is usually much shorter.
const SPOKEN_WORD_MARKERS: &[&str] = &[
    "unabridged",
    "abridged",
    "audiobook",
    "audio book",
    "(abook)",
    "h\u{f6}rspiel",
    "horspiel",
    "h\u{f6}rbuch",
    "horbuch",
    "radio play",
    "radio drama",
    "radio theatre",
    "spoken word",
    "hoerspiel",
    "dramatization",
    "dramatisation",
];

/// Genre tag values that mean spoken word rather than music.
const SPOKEN_WORD_GENRES: &[&str] = &[
    "speech",
    "audiobook",
    "audio book",
    "spoken word",
    "radio drama",
    "radio play",
    "h\u{f6}rspiel",
    "h\u{f6}rbuch",
    "hoerspiel",
    "podcast",
];

/// Whether text names spoken-word content.
pub(crate) fn text_is_spoken_word(text: &str) -> bool {
    let lowered = text.to_lowercase();
    SPOKEN_WORD_MARKERS
        .iter()
        .any(|marker| lowered.contains(marker))
}

/// Whether an observed genre tag is a spoken-word genre.
fn genre_is_spoken_word(genre: &str) -> bool {
    let lowered = genre.trim().to_lowercase();
    SPOKEN_WORD_GENRES.contains(&lowered.as_str())
}

/// Whether text uses serialized chapter naming (`CD1 - Kapitel 12`,
/// `Chapter 4 - The Long Night`).
///
/// Anchored deliberately: a bare substring match on "chapter" would also swallow
/// music tracks that happen to use the word, while a numbered chapter title is
/// the signature of an audiobook or radio play.
fn text_is_chapter_naming(text: &str) -> bool {
    let mut rest = text.trim().to_lowercase();
    // Strip an optional disc prefix such as "cd1 - " or "disc 2: ".
    for prefix in ["cd", "disc"] {
        if let Some(tail) = rest.strip_prefix(prefix) {
            let tail = tail.trim_start();
            let digits = tail.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 {
                let after = tail[digits..].trim_start();
                if let Some(after) = after.strip_prefix('-').or_else(|| after.strip_prefix(':')) {
                    rest = after.trim_start().to_owned();
                }
            }
        }
    }
    for word in ["kapitel", "chapter"] {
        if let Some(tail) = rest.strip_prefix(word) {
            let tail = tail.trim_start();
            if tail.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

/// Whether this track belongs to an excluded spoken-word release (ADR-0079).
fn is_spoken_word_media(genre: Option<&str>, release_title: &str, track_title: &str) -> bool {
    genre.is_some_and(genre_is_spoken_word)
        || text_is_spoken_word(release_title)
        || text_is_spoken_word(track_title)
        || text_is_chapter_naming(release_title)
        || text_is_chapter_naming(track_title)
}

/// Reason codes that mean the *source file* is junk rather than a catalog or
/// metadata decision (ADR-0078).
///
/// These are the three outcomes where no amount of operator review can make the
/// file usable: the audio does not decode, the format is outside the accepted
/// source set, or the converter failed terminally. They are deleted from the drop
/// instead of opening a review case.
const JUNK_SOURCE_REASONS: [&str; 3] = ["audio_invalid", "media.unsupported", "media.tool_failed"];

/// Whether a reason code identifies junk source bytes.
fn is_junk_source_reason(reason: &str) -> bool {
    JUNK_SOURCE_REASONS.contains(&reason)
}

/// Delete a junk source file, refusing anything that is not a regular file.
///
/// A symlink is never followed and never removed: deleting through it could
/// destroy unrelated bytes as the service user.
pub(crate) fn discard_junk_source(path: &std::path::Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => std::fs::remove_file(path).is_ok(),
        _ => false,
    }
}

fn quality_format(facts: &MediaFacts) -> QualityFormat {
    match facts.codec.as_str() {
        "flac" => QualityFormat::Flac,
        "aac" | "alac" => QualityFormat::M4a,
        "vorbis" => QualityFormat::Ogg,
        "opus" => QualityFormat::Opus,
        "pcm_s16le" | "pcm_s24le" | "pcm_s32le" => QualityFormat::Wav,
        _ => QualityFormat::Mp3,
    }
}

/// Whether a probed source codec carries lossless musical information.
///
/// `WavPack` is included because ADR-0076 already accepted it as lossless; this
/// helper preserves that behavior. `pcm_*` is lossless except for companding
/// (µ-law/A-law), which is lossy even though `FFmpeg` names it with the PCM prefix.
fn is_lossless_source(codec: &str) -> bool {
    if crate::media::is_dsd_codec(codec) {
        return true;
    }
    if codec.starts_with("pcm_") {
        return !matches!(
            codec,
            "pcm_mulaw" | "pcm_alaw" | "pcm_mulaw_planar" | "pcm_alaw_planar"
        );
    }
    matches!(
        codec,
        "flac" | "wav" | "wavpack" | "wv" | "alac" | "ape" | "wmalossless" | "tta" | "pcm"
    )
}

/// Whether a probed source codec is a verified lossy encoding.
///
/// WMA Voice is deliberately absent: it is speech/voice-over content and is
/// rejected in `media::plan` before it can enter the music conversion path.
fn is_lossy_source(codec: &str) -> bool {
    matches!(
        codec,
        "mp3"
            | "aac"
            | "aac_latm"
            | "m4a"
            | "ogg"
            | "opus"
            | "vorbis"
            | "wma"
            | "wmav1"
            | "wmav2"
            | "wmapro"
            | "pcm_mulaw"
            | "pcm_alaw"
            | "pcm_mulaw_planar"
            | "pcm_alaw_planar"
    )
}

fn quality_lineage(step: &MediaStep) -> SourceLineage {
    let codec = step.source.codec.as_str();
    if is_lossless_source(codec) {
        SourceLineage::VerifiedLossless
    } else if is_lossy_source(codec) {
        SourceLineage::VerifiedEncoded
    } else {
        SourceLineage::Unknown
    }
}

fn quality_audio_facts(step: &MediaStep) -> AudioFacts {
    let facts = &step.published_facts;
    AudioFacts {
        media_format: quality_format(facts),
        bitrate_kbps: facts.bitrate_kbps,
        sample_rate_hz: facts.sample_rate_hz,
        channel_count: facts.channel_count,
        lossless: matches!(
            quality_format(facts),
            QualityFormat::Flac | QualityFormat::Wav
        ),
        lineage: quality_lineage(step),
        decoded_ok: facts.decode_verified,
        duration_ms: Some(facts.duration_ms),
        output_profile_verified: facts.matches_target_profile(),
        clipping_detected: false,
    }
}

/// Target profile of the storage policy: a non-MP3 source is normalized to
/// MP3 320 kbps CBR at 48 kHz (ADR-0056 as-built D17). Every lossless arrival
/// is compared at this canonical post-normalization ceiling, so two lossless
/// rips of the same recording tie instead of the raw FLAC bitrate/sample rate
/// always beating the already-normalized incumbent and looping the ingest
/// (F-01). The incumbent wins a tie (ADR-0056 stability rule).
const LOSSLESS_TARGET_BITRATE_KBPS: u32 = 320;
const LOSSLESS_TARGET_SAMPLE_RATE_HZ: u32 = 48_000;

/// ADR-0056: lossless > lossy > unknown tier for audio quality comparison.
fn quality_tier(token: &str) -> u8 {
    if is_lossless_source(token) {
        2
    } else {
        u8::from(is_lossy_source(token))
    }
}

/// Collapse a lossless tier to the canonical post-normalization profile.
///
/// A stored lossless source is published as MP3 320 kbps / 48 kHz, so its raw
/// source bitrate and sample rate are no longer comparable with an incoming
/// FLAC's. Comparing at the canonical profile makes lossless-vs-lossless a tie
/// and keeps the incumbent, which is the ADR-0056 stability rule.
fn canonical_quality(tier: u8, bitrate_kbps: u32, sample_rate_hz: u32) -> (u8, u32, u32) {
    if tier == 2 {
        (
            2,
            LOSSLESS_TARGET_BITRATE_KBPS,
            LOSSLESS_TARGET_SAMPLE_RATE_HZ,
        )
    } else {
        (tier, bitrate_kbps, sample_rate_hz)
    }
}

/// ADR-0056/ADR-0059: comparable quality score for an incoming probe.
fn quality_of(facts: &MediaFacts) -> (u8, u32, u32) {
    canonical_quality(
        quality_tier(&facts.codec),
        u32::from(facts.bitrate_kbps.unwrap_or(0)),
        facts.sample_rate_hz.unwrap_or(0),
    )
}

/// ADR-0056/ADR-0059: comparable quality score for an incumbent preferred asset.
///
/// `source_lineage = verified_lossless` is authoritative over the stored
/// `media_format` because a normalized lossless source is published as `mp3`.
pub(crate) fn incumbent_quality(asset: &ingest_store::TrackAssetQuality) -> (u8, u32, u32) {
    let tier = if asset.source_lineage.as_deref() == Some("verified_lossless") {
        2
    } else {
        quality_tier(&asset.media_format)
    };
    canonical_quality(
        tier,
        u32::try_from(asset.bitrate_kbps.max(0)).unwrap_or(0),
        u32::try_from(asset.sample_rate_hz.max(0)).unwrap_or(0),
    )
}

/// A shared CUE image is never quarantined from a single track's decision;
/// the whole release directory is consumed or retained by the watcher.
fn quarantine_variant_source_for_track(
    volume: &Volume,
    track: &TrackInput,
) -> Result<Option<PathBuf>, std::io::Error> {
    if track.segment.is_some() {
        return Ok(None);
    }
    quarantine_variant_source(volume, &track.source)
}

/// Build the canonical metadata written into a normalized MP3.
fn media_tags_for_track(
    input: &ReleaseInput,
    track: &TrackInput,
    facts: &MediaFacts,
    title: &str,
) -> media::MediaTags {
    let main_artist = match &input.main_artist {
        MainArtistInput::Billing { name, .. } => Some(name.clone()),
        MainArtistInput::VariousArtists => Some("Various Artists".to_owned()),
    };
    media::MediaTags {
        title: Some(title.to_owned()),
        artist: track
            .credits
            .first()
            .map(|credit| credit.billing.clone())
            .or_else(|| main_artist.clone()),
        album: Some(input.title.clone()),
        album_artist: main_artist,
        year: Some(input.year.year()),
        track_number: Some(track.position.get()),
        disc_number: Some(track.disc.get()),
        genre: facts.genre.clone(),
    }
}

/// ADR-0056: source path relative to the inbound root (review matching).
fn variant_source_rel(volume: &Volume, source: &std::path::Path) -> String {
    crate::job_handlers::resolve_inbound_root(volume.root())
        .ok()
        .and_then(|root| {
            source
                .strip_prefix(&root)
                .ok()
                .map(|rel| rel.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| source.to_string_lossy().into_owned())
}

/// ADR-0056: move a losing source file out of the watched tree into a
/// sibling quarantine directory so later scans never rediscover it.
///
/// F-04: errors are returned, never swallowed. A caller must not audit a
/// "whack" or close the variant reviews unless the source actually left the
/// already-verified library. The only fallback is a copy-then-remove for a
/// cross-device rename; if the remove fails the copy is rolled back so the
/// operator sees the file in exactly one place.
fn quarantine_variant_source(
    volume: &Volume,
    source: &std::path::Path,
) -> Result<Option<PathBuf>, std::io::Error> {
    let inbound = match crate::job_handlers::resolve_inbound_root(volume.root()) {
        Ok(inbound) => inbound,
        // No mounted inbound tree means the source cannot be in the watched
        // `incoming/` tree, so there is nothing to move and no false claim of
        // quarantine is being made.
        Err("job.source.missing") => return Ok(None),
        Err(reason) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("inbound root unavailable: {reason}"),
            ));
        }
    };
    let Ok(rel) = source.strip_prefix(&inbound) else {
        // The caller may ingest a source outside the watched tree (for example
        // a direct pipeline call); that file cannot be rediscovered by the
        // watcher, so no quarantine move is required.
        return Ok(None);
    };
    let dest = inbound.join(".quarantine-variant-conflicts").join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(source, &dest) {
        Ok(()) => Ok(Some(dest)),
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
            std::fs::copy(source, &dest)?;
            if let Err(remove_error) = std::fs::remove_file(source) {
                let _ = std::fs::remove_file(&dest);
                return Err(remove_error);
            }
            Ok(Some(dest))
        }
        Err(error) => Err(error),
    }
}

/// ADR-0056: close open variant reviews for the resolved source.
async fn close_variant_reviews(
    pool: &PgPool,
    volume: &Volume,
    source: &std::path::Path,
) -> Result<(), IngestError> {
    let rel = variant_source_rel(volume, source);
    let src = source.to_string_lossy();
    crate::store::review::close_open_for_source(
        pool,
        MEMBERSHIP_VARIANT_CONFLICT,
        &[src.as_ref(), rel.as_str()],
        "auto-resolved by ADR-0056 variant routing",
    )
    .await
    .map(|_| ())
    .map_err(IngestError::Store)
}

/// ADR-0056: membership for an end-of-release addition.
///
/// The position is deliberately left unset (`append_as_addition`): the store
/// computes `MAX(position) + 1` inside the write transaction under the
/// release-addition advisory lock, so concurrent appends cannot race the
/// membership position unique constraint (F-05).
fn variant_addition_membership(
    release_id: ReleaseId,
    disc: DiscNumber,
) -> MembershipInput<'static> {
    MembershipInput {
        release_id,
        disc,
        position: TrackNumber::new(1).expect("1 is a valid placeholder position"),
        is_addition: true,
        append_as_addition: true,
        display_title: None,
        source_edition: None,
    }
}

fn format_of(facts: &MediaFacts) -> MediaFormat {
    match facts.codec.as_str() {
        "flac" => MediaFormat::Flac,
        "aac" | "alac" => MediaFormat::M4a,
        "vorbis" => MediaFormat::Ogg,
        "opus" => MediaFormat::Opus,
        "pcm_s16le" | "pcm_s24le" | "pcm_s32le" => MediaFormat::Wav,
        _ => MediaFormat::Mp3,
    }
}

#[cfg(test)]
mod quality_comparison_tests {
    use super::{incumbent_quality, quality_lineage, quality_of};
    use crate::media::{MediaFacts, MediaStep};
    use crate::storage::PublishedObject;
    use crate::store::ingest::TrackAssetQuality;
    use melodee_domain::quality::SourceLineage;

    fn incoming(codec: &str, bitrate_kbps: Option<u16>, sample_rate_hz: Option<u32>) -> MediaFacts {
        MediaFacts {
            container: codec.to_owned(),
            codec: codec.to_owned(),
            duration_ms: 1_000,
            bitrate_kbps,
            sample_rate_hz,
            channel_count: Some(2),
            byte_size: 1_024,
            decode_verified: true,
            genre: None,
        }
    }

    fn incumbent(
        media_format: &str,
        source_lineage: Option<&str>,
        bitrate_kbps: i32,
        sample_rate_hz: i32,
    ) -> TrackAssetQuality {
        TrackAssetQuality {
            asset_id: melodee_domain::ids::MediaAssetId::new(1).expect("asset id"),
            media_format: media_format.to_owned(),
            source_lineage: source_lineage.map(ToOwned::to_owned),
            bitrate_kbps,
            sample_rate_hz,
        }
    }

    #[test]
    fn incoming_flac_ties_normalized_lossless_incumbent() {
        // A stored FLAC was published as MP3 320/48k; the incoming raw FLAC
        // reports 950 kbps at 44.1 kHz. Both must compare at the canonical
        // post-normalization profile so the incumbent wins on a tie.
        let incoming = quality_of(&incoming("flac", Some(950), Some(44_100)));
        let incumbent =
            incumbent_quality(&incumbent("mp3", Some("verified_lossless"), 320, 48_000));
        assert_eq!(incoming, incumbent);
        assert_eq!(incoming, (2, 320, 48_000));
    }

    #[test]
    fn incoming_lossless_format_without_lineage_is_still_lossless() {
        let score = incumbent_quality(&incumbent("flac", None, 900, 44_100));
        assert_eq!(score, (2, 320, 48_000));
    }

    #[test]
    fn incoming_flac_beats_lossy_mp3() {
        let incoming = quality_of(&incoming("flac", Some(950), Some(44_100)));
        let incumbent = incumbent_quality(&incumbent("mp3", Some("verified_encoded"), 320, 48_000));
        assert!(incoming > incumbent);
        assert_eq!(incumbent, (1, 320, 48_000));
    }

    #[test]
    fn higher_bitrate_mp3_wins() {
        let incoming = quality_of(&incoming("mp3", Some(320), Some(48_000)));
        let incumbent = incumbent_quality(&incumbent("mp3", Some("verified_encoded"), 128, 44_100));
        assert!(incoming > incumbent);
    }

    #[test]
    fn lower_bitrate_mp3_loses() {
        let incoming = quality_of(&incoming("mp3", Some(128), Some(44_100)));
        let incumbent = incumbent_quality(&incumbent("mp3", Some("verified_encoded"), 320, 48_000));
        assert!(incoming < incumbent);
    }

    fn step_with_source_codec(codec: &str) -> MediaStep {
        MediaStep {
            source: incoming(codec, Some(5_645), Some(352_800)),
            published_facts: incoming("mp3", Some(320), Some(48_000)),
            published: PublishedObject {
                relative_path: "objects/sha256/source.mp3".to_owned(),
                byte_size: 1_024,
                reused: false,
            },
            digest: "a".repeat(64),
            source_digest: "b".repeat(64),
            normalized: true,
            fingerprint_path: std::path::PathBuf::from("source.mp3"),
            elapsed_ms: 1,
        }
    }

    #[test]
    fn spoken_word_content_is_excluded_but_music_is_not() {
        // ADR-0079: audiobooks and radio plays never enter the music catalog.
        // Markers are explicit words, matched case-insensitively, including the
        // German and punctuation forms the production library actually uses.
        for title in [
            "Atomic Habits (Unabridged)",
            "Fry's English Delight (Abook)",
            "Hörspiel: Die drei Fragezeichen",
            "Hoerspiel Klassiker",
            "Der Hörbuch Adventskalender",
            "BBC Radio Play: The Hobbit",
            "Radio Drama Collection",
            "Spoken Word Anthology",
            "A Dramatization of the Novel",
        ] {
            assert!(
                super::text_is_spoken_word(title),
                "{title} must be recognized as spoken word"
            );
        }
        for title in [
            "CD1 - Kapitel 12",
            "Kapitel 3",
            "Chapter 4 - The Long Night",
            "cd2: chapter 9",
        ] {
            assert!(
                super::text_is_chapter_naming(title),
                "{title} is chapter naming"
            );
        }
        for title in [
            "Chapter",
            "The Chapter House",
            "Kapitel",
            "Chapterhouse Lane",
        ] {
            assert!(
                !super::text_is_chapter_naming(title),
                "{title} is a title, not numbered chapter naming"
            );
        }
        // Music titles must never be caught by the markers.
        for title in [
            "Master Of Puppets",
            "69 Love Songs",
            "Long Ambients Two",
            "The Iliad",
            "Technobase.Fm Vol. 25",
            "Buffalo Springfield",
        ] {
            assert!(
                !super::text_is_spoken_word(title),
                "{title} is music and must not be excluded"
            );
        }
        for genre in ["Speech", "Audiobook", "Hörspiel", "Spoken Word", "Podcast"] {
            assert!(
                super::genre_is_spoken_word(genre),
                "{genre} genre is spoken word"
            );
        }
        for genre in ["Rock", "Techno", "Ambient", "Classical", "Electronic"] {
            assert!(!super::genre_is_spoken_word(genre), "{genre} is music");
        }
        assert!(super::is_spoken_word_media(
            Some("Speech"),
            "Some Release",
            "Chapter 1"
        ));
        assert!(super::is_spoken_word_media(
            None,
            "Atomic Habits (Unabridged)",
            "One"
        ));
        assert!(!super::is_spoken_word_media(
            None,
            "Master Of Puppets",
            "Battery"
        ));
    }

    #[test]
    fn junk_source_reasons_are_exactly_the_unusable_media_codes() {
        // ADR-0078: only these three codes identify junk bytes. Metadata and
        // identity outcomes must never delete a file.
        for reason in ["audio_invalid", "media.unsupported", "media.tool_failed"] {
            assert!(super::is_junk_source_reason(reason), "{reason} is junk");
        }
        for reason in [
            "source.incomplete",
            "ingest.identity_conflict",
            "ingest.identity_ambiguous",
            "ingest.membership_variant_conflict",
            "ingest.track_title_invalid",
            "ingest.release_title_invalid",
            "ingest.required_field_missing",
            "job.source.missing",
            "media.output_invalid",
        ] {
            assert!(
                !super::is_junk_source_reason(reason),
                "{reason} must never delete the source"
            );
        }
    }

    #[test]
    fn discard_junk_source_removes_only_regular_files() {
        let root = std::env::temp_dir().join(format!(
            "melodee-junk-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("root");

        let junk = root.join("corrupt.mp3");
        std::fs::write(&junk, b"not audio").expect("junk file");
        assert!(super::discard_junk_source(&junk), "regular junk is removed");
        assert!(!junk.exists());

        // A directory is never removed as a junk source.
        let directory = root.join("a-directory");
        std::fs::create_dir(&directory).expect("directory");
        assert!(!super::discard_junk_source(&directory));
        assert!(directory.exists(), "directories are never deleted");

        // A symlink is never followed, so its target survives.
        let target = root.join("real.mp3");
        std::fs::write(&target, b"real bytes").expect("target");
        #[cfg(unix)]
        {
            let link = root.join("link.mp3");
            std::os::unix::fs::symlink(&target, &link).expect("symlink");
            assert!(!super::discard_junk_source(&link));
            assert!(link.exists(), "the symlink itself is not removed");
            assert!(target.exists(), "the symlink target survives");
        }

        // A path that does not exist reports no removal instead of panicking.
        assert!(!super::discard_junk_source(&root.join("absent.mp3")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dsd_source_is_lossless_and_ties_other_lossless_sources() {
        // DSF probes as a DSD codec at the DSD64 PCM-equivalent rate; it must
        // compare in the lossless tier after normalization, like FLAC.
        let incoming = quality_of(&incoming("dsd_lsbf_planar", Some(5_645), Some(352_800)));
        assert_eq!(incoming, (2, 320, 48_000));
        let incumbent_lossless =
            incumbent_quality(&incumbent("mp3", Some("verified_lossless"), 320, 48_000));
        assert_eq!(
            incoming, incumbent_lossless,
            "two lossless rips tie and the incumbent is kept"
        );
        assert!(
            incoming > incumbent_quality(&incumbent("mp3", Some("verified_encoded"), 320, 48_000))
        );
        assert_eq!(
            quality_lineage(&step_with_source_codec("dsd_lsbf_planar")),
            SourceLineage::VerifiedLossless
        );
    }

    #[test]
    fn wavpack_source_is_lossless_and_ties_other_lossless_sources() {
        // WavPack (.wv) probes as the `wavpack` codec. It is a lossless source
        // normalized to MP3 like FLAC, so it compares in the lossless tier and
        // must never be scored as unknown.
        let incoming = quality_of(&incoming("wavpack", Some(900), Some(44_100)));
        assert_eq!(incoming, (2, 320, 48_000));
        assert_eq!(
            incoming,
            incumbent_quality(&incumbent("mp3", Some("verified_lossless"), 320, 48_000)),
            "two lossless rips tie and the incumbent is kept"
        );
        assert_eq!(
            quality_lineage(&step_with_source_codec("wavpack")),
            SourceLineage::VerifiedLossless
        );
        assert_eq!(super::quality_tier("wv"), 2);
        assert_eq!(super::quality_tier("wavpack"), 2);
    }

    #[test]
    fn alac_and_ape_are_lossless_and_tie_other_lossless_sources() {
        for codec in ["alac", "ape"] {
            let incoming = quality_of(&incoming(codec, Some(900), Some(44_100)));
            assert_eq!(
                incoming,
                incumbent_quality(&incumbent("mp3", Some("verified_lossless"), 320, 48_000)),
                "{codec} must compare as lossless and tie the incumbent"
            );
            assert_eq!(
                quality_lineage(&step_with_source_codec(codec)),
                SourceLineage::VerifiedLossless,
                "{codec} must record lossless lineage"
            );
            assert_eq!(super::quality_tier(codec), 2);
        }
    }

    #[test]
    fn aiff_pcm_is_lossless_but_companded_pcm_is_encoded() {
        for codec in ["pcm_s16be", "pcm_s24be", "pcm_s32be", "pcm_f32be"] {
            assert_eq!(
                quality_lineage(&step_with_source_codec(codec)),
                SourceLineage::VerifiedLossless
            );
            assert_eq!(super::quality_tier(codec), 2);
        }
        for codec in ["pcm_mulaw", "pcm_alaw"] {
            assert_eq!(
                quality_lineage(&step_with_source_codec(codec)),
                SourceLineage::VerifiedEncoded
            );
            assert_eq!(super::quality_tier(codec), 1);
        }
    }

    #[test]
    fn wma_lossless_is_lossless_and_wma_lossy_is_encoded() {
        assert_eq!(
            quality_lineage(&step_with_source_codec("wmalossless")),
            SourceLineage::VerifiedLossless
        );
        assert_eq!(super::quality_tier("wmalossless"), 2);
        for codec in ["wmav1", "wmav2", "wmapro"] {
            assert_eq!(
                quality_lineage(&step_with_source_codec(codec)),
                SourceLineage::VerifiedEncoded
            );
            assert_eq!(super::quality_tier(codec), 1);
        }
        assert_eq!(super::quality_tier("wma"), 1);
    }

    #[test]
    fn dst_is_dsd_lossless() {
        let incoming = quality_of(&incoming("dst", Some(5_645), Some(352_800)));
        assert_eq!(incoming, (2, 320, 48_000));
        assert_eq!(
            quality_lineage(&step_with_source_codec("dst")),
            SourceLineage::VerifiedLossless
        );
        assert_eq!(super::quality_tier("dst"), 2);
    }
}
