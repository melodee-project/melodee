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
    CreditPosition, CreditRole, TrackCredit, TrackCredits, parse_billing,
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
    let cover = attach_cover_for_report(pool, volume, volume_id, input, &report, now).await;
    if let Some(release) = report.release.as_ref() {
        let _ = super::cover::attach_artist_artwork(
            pool,
            volume,
            volume_id,
            release.public_id.as_uuid(),
            &input.source_root,
            now,
        )
        .await;
        let _ = super::cover::attach_legacy_artwork_gallery(
            pool,
            volume,
            volume_id,
            release.public_id.as_uuid(),
            &input.source_root,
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
pub async fn attach_cover_for_report(
    pool: &PgPool,
    volume: &Volume,
    volume_id: i64,
    input: &ReleaseInput,
    report: &ReleaseReport,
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
    )
    .await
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
        let identity_title = live_identity_title(&track.title, input.classification);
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

        // Exact-byte identity is one bounded read of the source. It is computed
        // here and reused by publication instead of hashing the same file again.
        let source_digest = media::digest_of_task(source_path.clone()).await?;
        // Exact byte identity is decided before decode work. If these bytes were
        // already verified by an earlier ingestion, a probe-only pass may skip
        // the redundant full decode; scalar facts are still compared below.
        let digest_owners = catalog::digest_owners(pool, "sha256", &source_digest).await?;
        let stored = if digest_owners.is_empty() {
            None
        } else {
            catalog::asset_facts_by_digest(pool, "sha256", &source_digest).await?
        };
        let inspected = match stored.as_ref().filter(|facts| facts.is_trustworthy()) {
            Some(stored_facts) => {
                match media::inspect_task_trusted(source_path.clone(), cancel.clone()).await {
                    Ok(facts) if stored_facts.matches(&facts) => Ok(facts),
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
                let review = record_review(
                    pool,
                    input,
                    &track_public_id,
                    Some(&track.source),
                    error.reason_code(),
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
        any_inspected = true;
        mark(pool, input, Milestone::Inspected, now, fence).await?;
        inspect_timer.finish(StageOutcome::Succeeded);

        let resolve_timer = StageTimer::start(Stage::Resolve);
        // Resolve credits before admission: an unresolved Artist is a missing
        // required credit, not a fabricated one.
        let resolved = match resolve_credits(pool, &track.credits, &mut effects).await? {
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
            let mut sorted_primary: Vec<i64> =
                primary_ids.iter().map(|artist| artist.raw()).collect();
            sorted_primary.sort_unstable();
            sorted_primary.dedup();
            let compatible: Vec<&catalog::DigestOwner> = digest_owners
                .iter()
                .filter(|owner| {
                    owner.title_key == identity_key.as_str()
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
                            quarantine_variant_source(volume, &track.source);
                            close_variant_reviews(pool, volume, &track.source).await?;
                            crate::store::operations::record_variant_resolution(
                                pool,
                                &variant_source_rel(volume, &track.source),
                                &format!(
                                    "whack: identical bytes to committed track {}",
                                    owner.track.raw()
                                ),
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
                            continue;
                        }
                        let addition =
                            variant_addition_membership(pool, release_ref.id, track.disc).await?;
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
                let (inc_fmt, inc_bitrate, inc_rate) =
                    ingest_store::track_asset_quality(pool, incumbent.raw())
                        .await?
                        .unwrap_or_else(|| (String::new(), 0, 0));
                let incoming = quality_of(&facts);
                let incumbent_score = (
                    quality_tier(&inc_fmt),
                    u32::try_from(inc_bitrate.max(0)).unwrap_or(0),
                    u32::try_from(inc_rate.max(0)).unwrap_or(0),
                );
                if incoming > incumbent_score {
                    // Replace: publish the better file and swap the preferred asset.
                    ensure_fence(fence).await?;
                    let step = media::prepare_and_publish_task_verified(
                        volume.clone(),
                        owner_epoch,
                        source_path.clone(),
                        facts.clone(),
                        source_digest.clone(),
                        workspace.path().to_path_buf(),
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
                    ingest_store::swap_preferred_asset(pool, incumbent.raw(), &asset, &location)
                        .await?;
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
                    reports.push(TrackReport {
                        position: track.position,
                        title: track.title.clone(),
                        action: TrackAction::Published,
                        track: None,
                        asset_id: None,
                        digest: Some(source_digest.clone()),
                        reason: None,
                    });
                    resolve_timer.finish(StageOutcome::Succeeded);
                    continue;
                }
                // Incumbent wins: quarantine the weaker duplicate.
                quarantine_variant_source(volume, &track.source);
                close_variant_reviews(pool, volume, &track.source).await?;
                crate::store::operations::record_variant_resolution(
                    pool,
                    &variant_source_rel(volume, &track.source),
                    &format!(
                        "whack: incumbent track {} quality >= incoming {:?}",
                        incumbent.raw(),
                        incoming
                    ),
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
                continue;
            }
            if candidates.len() == 1 {
                // Same song committed to another release: merge it into this
                // release as an end addition, reusing the canonical Track.
                let addition =
                    variant_addition_membership(pool, release_ref.id, track.disc).await?;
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
            let addition = variant_addition_membership(pool, release_ref.id, track.disc).await?;
            membership = addition;
        }

        resolve_timer.finish(StageOutcome::Succeeded);

        let publish_timer = StageTimer::start(Stage::Publish);
        // Fence immediately before publication: stale bytes must not be placed
        // into the library after a retry owns the job.
        ensure_fence(fence).await?;
        let step: MediaStep = media::prepare_and_publish_task_verified(
            volume.clone(),
            owner_epoch,
            source_path.clone(),
            facts.clone(),
            source_digest.clone(),
            workspace.path().to_path_buf(),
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
                adopt_if_unset: true,
                attempt: fence.map(|fence| {
                    let (job, owner_epoch) = fence.attempt();
                    crate::store::ingest::AttemptFence { job, owner_epoch }
                }),
            },
        )
        .await?;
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
            verified_source.path(),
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

fn quality_lineage(step: &MediaStep) -> SourceLineage {
    match step.source.codec.as_str() {
        "flac" | "pcm_s16le" | "pcm_s24le" | "pcm_s32le" => SourceLineage::VerifiedLossless,
        "mp3" | "aac" | "alac" | "vorbis" | "opus" => SourceLineage::VerifiedEncoded,
        _ => SourceLineage::Unknown,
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

/// ADR-0056: lossless > lossy > unknown tier for audio quality comparison.
fn quality_tier(token: &str) -> u8 {
    match token {
        "flac" | "wav" | "alac" | "pcm" | "pcm_s16le" | "pcm_s24le" | "pcm_s32le" | "ape"
        | "wv" | "tta" => 2,
        "mp3" | "aac" | "m4a" | "ogg" | "opus" | "vorbis" | "wma" => 1,
        _ => 0,
    }
}

/// ADR-0056: comparable quality score for an incoming probe.
fn quality_of(facts: &MediaFacts) -> (u8, u32, u32) {
    (
        quality_tier(&facts.codec),
        u32::from(facts.bitrate_kbps.unwrap_or(0)),
        facts.sample_rate_hz.unwrap_or(0),
    )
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
fn quarantine_variant_source(volume: &Volume, source: &std::path::Path) {
    let Ok(inbound) = crate::job_handlers::resolve_inbound_root(volume.root()) else {
        return;
    };
    let Ok(rel) = source.strip_prefix(&inbound) else {
        return;
    };
    let dest = inbound.join(".quarantine-variant-conflicts").join(rel);
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::rename(source, dest);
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
async fn variant_addition_membership(
    pool: &PgPool,
    release_id: ReleaseId,
    disc: DiscNumber,
) -> Result<MembershipInput<'static>, IngestError> {
    let position = ingest_store::next_addition_position(
        pool,
        release_id,
        i16::try_from(disc.get()).unwrap_or(1),
    )
    .await?;
    Ok(MembershipInput {
        release_id,
        disc,
        position: TrackNumber::new(position).map_err(|_| {
            IngestError::Store(StoreError::InvalidInput("position out of range".to_owned()))
        })?,
        is_addition: true,
        display_title: None,
        source_edition: None,
    })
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
