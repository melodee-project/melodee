//! Atomic Catalog commit for one accepted Track asset (S1-04).
//!
//! Publication (file bytes) happens before this call and is a separate recoverable
//! step. Everything that makes the published object a Catalog fact — canonical
//! Track, credits, media asset, storage location, preferred reference and Release
//! membership — commits in **one** PostgreSQL transaction. A crash cannot leave a
//! half-registered Track that looks playable.
//!
//! Race handling:
//!
//! * a Track-identity advisory lock covers `(title_key, primary Artists)`;
//!   competing workers that both believed a Track was new re-check inside the lock
//!   and converge on one identity;
//! * the asset digest unique constraint decides exact-byte reuse;
//! * the membership position unique constraint keeps one occurrence per position.
//!
//! No binary content is written here: the asset is digest text plus scalars.

use melodee_domain::credit::{CreditPosition, CreditRole};
use melodee_domain::ids::{MediaAssetId, MembershipId, ReleaseId, TrackId};
use melodee_domain::membership::{DiscNumber, TrackNumber};
use melodee_domain::public_id::{PublicId, kind};
use melodee_domain::text::{DisplayText, search_key};
use melodee_domain::track::Track;
use sqlx::PgPool;
use sqlx::types::Uuid;

use super::{StoreError, constraints, is_constraint};

/// Advisory-lock class for Track title/performance-Artist resolution.
pub const TRACK_RESOLUTION_LOCK_CLASS: i32 = 1_000_003;

/// Advisory-lock class for computing the next end-of-release addition position.
///
/// The position is `MAX(position) + 1`; two workers appending to the same
/// `(release, disc)` must serialize around that read so the unique membership
/// constraint cannot turn a benign append into `MembershipPositionTaken`.
pub const RELEASE_ADDITION_LOCK_CLASS: i32 = 1_000_004;

/// One resolved Artist credit to persist with a new Track.
#[derive(Debug, Clone)]
pub struct NewTrackCredit<'a> {
    /// Resolved canonical Artist.
    pub artist_id: melodee_domain::ids::ArtistId,
    /// Controlled role.
    pub role: CreditRole,
    /// Presentation position within the role.
    pub position: CreditPosition,
    /// Source billing text retained as evidence.
    pub billing: Option<&'a DisplayText>,
}

/// The Track a commit targets.
#[derive(Debug, Clone)]
pub enum TrackTarget<'a> {
    /// A Track resolved to an existing canonical identity.
    Existing(TrackId),
    /// A candidate new Track with its resolved credits.
    New {
        /// Validated display title.
        title: &'a DisplayText,
        /// Credits resolved before the commit.
        credits: Vec<NewTrackCredit<'a>>,
    },
    /// A distinct canonical Track explicitly approved through identity review.
    ///
    /// Used when exact bytes are shared by recordings whose semantic identity
    /// conflicts. Unlike [`TrackTarget::New`], the commit does not collapse the
    /// Track back onto an existing title + primary-Artist match; the caller has
    /// already made the distinct-identity decision.
    ReviewedDistinct {
        /// Validated display title.
        title: &'a DisplayText,
        /// Credits resolved before the commit.
        credits: Vec<NewTrackCredit<'a>>,
    },
}

/// Scalar media-asset facts for the commit.
#[derive(Debug, Clone, Copy)]
pub struct AssetFacts<'a> {
    /// Digest algorithm (currently `sha256`).
    pub digest_algorithm: &'a str,
    /// Lowercase hex digest.
    pub content_digest: &'a str,
    /// Byte size.
    pub byte_size: i64,
    /// Stored format identifier.
    pub media_format: &'a str,
    /// Verified sample rate.
    pub sample_rate_hz: Option<i32>,
    /// Verified channel count.
    pub channel_count: Option<i16>,
    /// Verified duration.
    pub duration_ms: Option<i64>,
    /// Nominal bitrate when the format defines one.
    pub bitrate_kbps: Option<i16>,
    /// Measured source lineage (`verified_lossless`, `verified_encoded`, etc.).
    pub source_lineage: Option<&'a str>,
}

/// A storage location already written by the publication step.
#[derive(Debug, Clone, Copy)]
pub struct LocationInput<'a> {
    /// Registered volume key.
    pub volume_id: i64,
    /// Deterministic relative object path.
    pub relative_path: &'a str,
    /// Verified byte size.
    pub byte_size: i64,
    /// Asset generation.
    pub generation: i32,
    /// Volume owner epoch presented by the worker.
    pub owner_epoch: i64,
}

/// Release membership to ensure.
#[derive(Debug, Clone)]
pub struct MembershipInput<'a> {
    /// Containing Release.
    pub release_id: ReleaseId,
    /// Disc context.
    pub disc: DiscNumber,
    /// Position within the disc. Ignored when `append_as_addition` is set.
    pub position: TrackNumber,
    /// Whether this is an accepted addition beyond the original sequence.
    pub is_addition: bool,
    /// Compute the position as `MAX(position) + 1` inside the write transaction
    /// under the release-addition advisory lock. Used for end-of-release
    /// additions whose slot is not known before publication (F-05).
    pub append_as_addition: bool,
    /// Justified contextual title override.
    pub display_title: Option<&'a DisplayText>,
    /// Compact source-edition provenance.
    pub source_edition: Option<&'a str>,
}

/// Durable job attempt that must still own its lease inside the commit
/// transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttemptFence {
    /// Job row identifier.
    pub job: i64,
    /// Claim epoch observed by the executing worker.
    pub owner_epoch: i64,
}

/// The complete commit request for one accepted Track.
#[derive(Debug, Clone)]
pub struct CommitTrackInput<'a> {
    /// Existing or new Track target.
    pub target: TrackTarget<'a>,
    /// Published asset facts.
    pub asset: AssetFacts<'a>,
    /// Published object location.
    pub location: LocationInput<'a>,
    /// Release membership.
    pub membership: MembershipInput<'a>,
    /// Verified pre-normalization source digest, when it differs from the
    /// published `content_digest` (ADR-0060). Recorded as derived lookup
    /// evidence in the same transaction.
    pub source_digest: Option<&'a str>,
    /// Whether a Track without a preferred asset may adopt this one. An incumbent
    /// preferred asset is never replaced here (automatic upgrades are disabled).
    pub adopt_if_unset: bool,
    /// When present, the commit is refused unless the job still holds this exact
    /// claim epoch. The row lock serializes with claim, retry and heartbeat.
    pub attempt: Option<AttemptFence>,
}

/// Result of one committed Track asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedTrack {
    /// Canonical Track.
    pub track: Track,
    /// Immutable asset.
    pub asset_id: MediaAssetId,
    /// Location row key.
    pub location_id: i64,
    /// Membership row key.
    pub membership_id: MembershipId,
    /// Whether the Track was created by this call.
    pub created_track: bool,
    /// Whether the asset was created by this call.
    pub created_asset: bool,
    /// Whether a new membership occurrence was added.
    pub membership_added: bool,
}

/// Resolve the membership `(disc, position)` inside the caller's transaction.
///
/// An end-of-release addition (`append_as_addition`) computes `MAX(position) + 1`
/// while holding the per-`(release, disc)` advisory lock, so concurrent appends
/// serialize and cannot race the unique membership constraint (F-05).
async fn resolve_membership_slot(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    membership: &MembershipInput<'_>,
) -> Result<(i16, i16), StoreError> {
    let disc = i16::try_from(membership.disc.get())
        .map_err(|_| StoreError::InvalidInput("disc number out of storage range".to_owned()))?;
    let position = if membership.append_as_addition {
        sqlx::query("SELECT pg_advisory_xact_lock($1::int, hashtext($2)::int)")
            .bind(RELEASE_ADDITION_LOCK_CLASS)
            .bind(format!("{}:{disc}", membership.release_id.raw()))
            .execute(&mut **transaction)
            .await?;
        let (max_position,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(MAX(position), 0) FROM release_membership \
             WHERE release_id = $1 AND disc_number = $2",
        )
        .bind(membership.release_id.raw())
        .bind(disc)
        .fetch_one(&mut **transaction)
        .await?;
        i16::try_from(max_position.saturating_add(1))
            .map_err(|_| StoreError::InvalidInput("position out of storage range".to_owned()))?
    } else {
        i16::try_from(membership.position.get())
            .map_err(|_| StoreError::InvalidInput("position out of storage range".to_owned()))?
    };
    Ok((disc, position))
}

/// Commit a published Track asset and its relationships atomically.
///
/// # Errors
/// Returns [`StoreError::TrackAmbiguous`] when a concurrent/new candidate is
/// ambiguous, [`StoreError::DuplicateAsset`] when the bytes already belong to a
/// different Track, [`StoreError::MembershipPositionTaken`] when another Track
/// occupies the position, and [`StoreError`] for database failure.
#[allow(clippy::too_many_lines)] // one transaction boundary, kept visible as one unit
pub async fn commit_track(
    pool: &PgPool,
    input: &CommitTrackInput<'_>,
) -> Result<CommittedTrack, StoreError> {
    let mut transaction = pool.begin().await?;
    // Fast, non-blocking rejection for an already-replaced attempt. The
    // authoritative check is still the row lock taken at the commit boundary
    // below; this only preserves the invariant that a stale attempt is refused
    // before it performs meaningful work.
    if let Some(fence) = input.attempt
        && !super::jobs::owns_attempt(pool, fence.job, fence.owner_epoch).await?
    {
        return Err(StoreError::StaleAttempt);
    }
    // The fence is verified again at the actual commit boundary, after any
    // potentially blocking domain writes. The job row is not locked across those
    // waits (which could deadlock with a heartbeat or a replacement attempt);
    // locking it here and committing immediately makes the epoch check atomic
    // with the commit.

    let (track_id, track_public_id, track_title, created_track) = match &input.target {
        TrackTarget::Existing(id) => {
            let (public_id, title): (Uuid, String) = sqlx::query_as(
                "SELECT public_id, title FROM track WHERE id = $1 AND retired_at IS NULL",
            )
            .bind(id.raw())
            .fetch_optional(&mut *transaction)
            .await?
            .ok_or(StoreError::NotFound)?;
            (*id, PublicId::from_uuid(public_id), title, false)
        }
        TrackTarget::New { title, credits } | TrackTarget::ReviewedDistinct { title, credits } => {
            let force_new = matches!(&input.target, TrackTarget::ReviewedDistinct { .. });
            let key = search_key(title.as_str()).ok_or_else(|| {
                StoreError::InvalidInput("track title has no usable search key".to_owned())
            })?;
            // Canonical identity is a title + exact primary-Artist set. Featured
            // credits are performance evidence, not identity evidence, so they
            // must not make two different primary Artists share a Track.
            let mut sorted: Vec<i64> = credits
                .iter()
                .filter(|credit| credit.role == CreditRole::PrimaryArtist)
                .map(|credit| credit.artist_id.raw())
                .collect();
            sorted.sort_unstable();
            sorted.dedup();
            if sorted.is_empty() {
                return Err(StoreError::InvalidInput(
                    "a new canonical Track requires a primary Artist credit".to_owned(),
                ));
            }
            // ADR-0061: title keys that fold to the same canonical key must
            // share the identity lock, so a decorated and a clean arrival cannot
            // both create a Track.
            let canonical_key: String =
                sqlx::query_scalar("SELECT melodee_canonical_track_key($1)")
                    .bind(key.as_str())
                    .fetch_one(&mut *transaction)
                    .await?;
            let scope = format!(
                "{canonical_key}|{}",
                sorted
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            sqlx::query("SELECT pg_advisory_xact_lock($1::int, hashtext($2)::int)")
                .bind(TRACK_RESOLUTION_LOCK_CLASS)
                .bind(scope.as_str())
                .execute(&mut *transaction)
                .await?;

            // Re-check inside the lock: another worker may have created the Track
            // after the pre-publication lookup returned no candidate.
            let rows: Vec<(i64, Uuid, bool)> = if force_new {
                Vec::new()
            } else {
                sqlx::query_as(
                    "SELECT t.id, t.public_id, (t.title_key = $1) AS exact FROM track t \
                     WHERE (t.title_key = $1 \
                            OR t.canonical_title_key = melodee_canonical_track_key($1)) \
                       AND t.retired_at IS NULL \
                       AND ( \
                         SELECT COALESCE(array_agg(DISTINCT c.artist_id ORDER BY c.artist_id), \
                                         ARRAY[]::bigint[]) \
                         FROM track_artist_credit c \
                         WHERE c.track_id = t.id AND c.role = 'primary_artist' \
                       ) = $2::bigint[] \
                     ORDER BY (t.title_key = $1) DESC, t.id LIMIT 2",
                )
                .bind(key.as_str())
                .bind(&sorted)
                .fetch_all(&mut *transaction)
                .await?
            };
            // ADR-0061: prefer an exact raw-key match when one exists; otherwise
            // the folded canonical matches decide identity.
            let has_exact = rows.iter().any(|(_, _, exact)| *exact);
            let existing: Vec<(i64, Uuid)> = rows
                .into_iter()
                .filter(|(_, _, exact)| !has_exact || *exact)
                .map(|(id, public_id, _)| (id, public_id))
                .collect();
            match existing.as_slice() {
                [] => {
                    let public_id = PublicId::<kind::Track>::generate();
                    let (id,): (i64,) = sqlx::query_as(
                        "INSERT INTO track (public_id, title, title_key) \
                         VALUES ($1, $2, $3) RETURNING id",
                    )
                    .bind(public_id.as_uuid())
                    .bind(title.as_str())
                    .bind(key.as_str())
                    .fetch_one(&mut *transaction)
                    .await?;
                    for credit in credits {
                        sqlx::query(
                            "INSERT INTO track_artist_credit \
                             (track_id, artist_id, role, position, billing_text) \
                             VALUES ($1, $2, $3, $4, $5)",
                        )
                        .bind(id)
                        .bind(credit.artist_id.raw())
                        .bind(credit.role.as_str())
                        .bind(i16::try_from(credit.position.get()).map_err(|_| {
                            StoreError::InvalidInput("credit position out of range".to_owned())
                        })?)
                        .bind(credit.billing.map(DisplayText::as_str))
                        .execute(&mut *transaction)
                        .await?;
                    }
                    (
                        TrackId::new(id)
                            .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                        public_id,
                        title.as_str().to_owned(),
                        true,
                    )
                }
                [(id, public_id)] => (
                    TrackId::new(*id)
                        .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                    PublicId::from_uuid(*public_id),
                    title.as_str().to_owned(),
                    false,
                ),
                _ => {
                    return Err(StoreError::TrackAmbiguous {
                        candidates: existing.len(),
                    });
                }
            }
        }
    };

    // Asset identity is decided by the digest unique constraint, not by in-memory
    // state.
    let inserted_asset: Option<(i64, Uuid)> = sqlx::query_as(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms, bitrate_kbps, source_lineage, \
          published_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now()) \
         ON CONFLICT (track_id, digest_algorithm, content_digest) DO NOTHING RETURNING id, public_id",
    )
    .bind(PublicId::<kind::MediaAsset>::generate().as_uuid())
    .bind(track_id.raw())
    .bind(input.asset.digest_algorithm)
    .bind(input.asset.content_digest)
    .bind(input.asset.byte_size)
    .bind(input.asset.media_format)
    .bind(input.asset.sample_rate_hz)
    .bind(input.asset.channel_count)
    .bind(input.asset.duration_ms)
    .bind(input.asset.bitrate_kbps)
    .bind(input.asset.source_lineage)
    .fetch_optional(&mut *transaction)
    .await?;
    let (asset_id, created_asset) = if let Some((id, _)) = inserted_asset {
        (
            MediaAssetId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            true,
        )
    } else {
        let existing: Option<(i64, i64, String)> = sqlx::query_as(
            "SELECT id, track_id, lifecycle_state FROM media_asset \
             WHERE track_id = $1 AND digest_algorithm = $2 AND content_digest = $3",
        )
        .bind(track_id.raw())
        .bind(input.asset.digest_algorithm)
        .bind(input.asset.content_digest)
        .fetch_optional(&mut *transaction)
        .await?;
        let (id, owning_track, lifecycle) = existing.ok_or_else(|| {
            StoreError::InvalidInput("asset conflict without an existing row".to_owned())
        })?;
        if lifecycle != "available" {
            return Err(StoreError::AssetNotAvailable { state: lifecycle });
        }
        // The conflict target is (track, algorithm, digest): a reviewed distinct
        // Track already owning the same bytes inserts a new association above and
        // never reaches this branch. A different owning Track here would mean the
        // insert did not conflict, so this guard only protects invariants.
        if owning_track != track_id.raw() {
            return Err(StoreError::DuplicateAsset {
                digest_algorithm: input.asset.digest_algorithm.to_owned(),
                content_digest: input.asset.content_digest.to_owned(),
            });
        }
        (
            MediaAssetId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            false,
        )
    };

    if let Some(source_digest) = input.source_digest
        && source_digest != input.asset.content_digest
    {
        sqlx::query(
            "INSERT INTO media_asset_source_digest \
             (media_asset_id, digest_algorithm, source_digest) VALUES ($1, $2, $3) \
             ON CONFLICT (media_asset_id, digest_algorithm, source_digest) DO NOTHING",
        )
        .bind(asset_id.raw())
        .bind(input.asset.digest_algorithm)
        .bind(source_digest)
        .execute(&mut *transaction)
        .await?;
    }

    let inserted_location: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch) \
         VALUES ($1, $2, $3, $4, 'staged', $5, $6) \
         ON CONFLICT (asset_id, generation) DO NOTHING RETURNING id",
    )
    .bind(asset_id.raw())
    .bind(input.location.volume_id)
    .bind(input.location.relative_path)
    .bind(input.location.byte_size)
    .bind(input.location.generation)
    .bind(input.location.owner_epoch)
    .fetch_optional(&mut *transaction)
    .await?;
    let location_id = if let Some((id,)) = inserted_location {
        // The object was digest-verified before this transaction; record the
        // durable transition instead of claiming an earlier state.
        sqlx::query(
            "UPDATE asset_location SET state = 'verified', verified_at = now(), \
             published_at = COALESCE(published_at, now()) \
             WHERE id = $1 AND state = 'staged'",
        )
        .bind(id)
        .execute(&mut *transaction)
        .await?;
        id
    } else {
        let existing: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, relative_path FROM asset_location WHERE asset_id = $1 AND generation = $2",
        )
        .bind(asset_id.raw())
        .bind(input.location.generation)
        .fetch_optional(&mut *transaction)
        .await?;
        let (id, path) = existing.ok_or_else(|| {
            StoreError::InvalidInput("location conflict without an existing row".to_owned())
        })?;
        if path != input.location.relative_path {
            return Err(StoreError::LocationConflict {
                existing_path: path,
            });
        }
        id
    };

    if input.adopt_if_unset {
        sqlx::query(
            "UPDATE track SET preferred_asset_id = COALESCE(preferred_asset_id, $1), \
             updated_at = now() WHERE id = $2",
        )
        .bind(asset_id.raw())
        .bind(track_id.raw())
        .execute(&mut *transaction)
        .await?;
    }

    let (disc, position) = resolve_membership_slot(&mut transaction, &input.membership).await?;
    let is_addition = input.membership.is_addition || input.membership.append_as_addition;
    let membership_public_id = PublicId::<kind::Membership>::generate();
    // ADR-0080: a Track belongs to a Release at most once. A source file that
    // resolves to a Track already placed in this Release is a duplicate of that
    // placement, whatever position it declares; the audio decision above has
    // already run, so the placement itself is simply not created again. Without
    // this check a soundtrack reprise, a discography drop or a folded edition
    // silently adds the same Track at a second position, which inflates the
    // release tracklist and never triggers the duplicate workflow (that workflow
    // is keyed on an occupied slot, and this slot is free).
    {
        let already_placed: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM release_membership WHERE release_id = $1 AND track_id = $2 LIMIT 1",
        )
        .bind(input.membership.release_id.raw())
        .bind(track_id.raw())
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some((id,)) = already_placed {
            if let Some(fence) = input.attempt {
                super::jobs::verify_attempt_in_tx(&mut transaction, fence.job, fence.owner_epoch)
                    .await?;
            }
            transaction.commit().await?;
            let track = Track::new(track_id, track_public_id, track_title.as_str())
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?;
            return Ok(CommittedTrack {
                track,
                asset_id,
                location_id,
                membership_id: MembershipId::new(id)
                    .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                created_track,
                created_asset,
                membership_added: false,
            });
        }
    }
    let inserted_membership: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO release_membership \
         (public_id, release_id, track_id, disc_number, position, is_addition, \
          display_title, source_edition) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (release_id, disc_number, position) DO NOTHING RETURNING id",
    )
    .bind(membership_public_id.as_uuid())
    .bind(input.membership.release_id.raw())
    .bind(track_id.raw())
    .bind(disc)
    .bind(position)
    .bind(is_addition)
    .bind(input.membership.display_title.map(DisplayText::as_str))
    .bind(input.membership.source_edition)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|error| {
        if is_constraint(&error, &[constraints::MEMBERSHIP_POSITION_UNIQUE]) {
            StoreError::MembershipPositionTaken {
                release_id: input.membership.release_id.raw(),
                disc_number: disc,
                position,
            }
        } else {
            StoreError::Database(error)
        }
    })?;
    let (membership_id, membership_added) = if let Some((id,)) = inserted_membership {
        (
            MembershipId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            true,
        )
    } else {
        let existing: Option<(i64, i64)> = sqlx::query_as(
            "SELECT id, track_id FROM release_membership \
             WHERE release_id = $1 AND disc_number = $2 AND position = $3",
        )
        .bind(input.membership.release_id.raw())
        .bind(disc)
        .bind(position)
        .fetch_optional(&mut *transaction)
        .await?;
        let (id, existing_track) = existing.ok_or_else(|| {
            StoreError::InvalidInput("membership conflict without an existing row".to_owned())
        })?;
        if existing_track != track_id.raw() {
            return Err(StoreError::MembershipPositionTaken {
                release_id: input.membership.release_id.raw(),
                disc_number: disc,
                position,
            });
        }
        (
            MembershipId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            false,
        )
    };

    if let Some(fence) = input.attempt {
        super::jobs::verify_attempt_in_tx(&mut transaction, fence.job, fence.owner_epoch).await?;
    }
    transaction.commit().await?;

    let track = Track::new(track_id, track_public_id, track_title.as_str())
        .map_err(|error| StoreError::InvalidInput(error.to_string()))?;

    // `ReleaseMembership` is not returned here, but its public identifier is
    // generated above and the row is durable. The caller uses the key.
    let _ = membership_public_id;
    Ok(CommittedTrack {
        track,
        asset_id,
        location_id,
        membership_id,
        created_track,
        created_asset,
        membership_added,
    })
}

/// Ensure one Release membership occurrence without requiring a new asset.
///
/// Used when exact audio bytes are reused: the only Catalog effect may be a new
/// membership (for example a compilation referencing owned Tracks).
///
/// # Errors
/// Returns [`StoreError::MembershipPositionTaken`] when another Track occupies the
/// position and [`StoreError`] for database failure.
pub async fn ensure_membership(
    pool: &PgPool,
    membership: &MembershipInput<'_>,
    track_id: TrackId,
    attempt: Option<AttemptFence>,
) -> Result<(MembershipId, bool), StoreError> {
    let mut transaction = pool.begin().await?;
    let (disc, position) = resolve_membership_slot(&mut transaction, membership).await?;
    let is_addition = membership.is_addition || membership.append_as_addition;
    // ADR-0080: one placement per (Release, Track). See `commit_track` for the
    // rationale; this is the path the duplicate-workflow "keep incumbent" branch
    // uses, so the invariant has to hold here too.
    {
        let already_placed: Option<(i64,)> = sqlx::query_as(
            "SELECT id FROM release_membership WHERE release_id = $1 AND track_id = $2 LIMIT 1",
        )
        .bind(membership.release_id.raw())
        .bind(track_id.raw())
        .fetch_optional(&mut *transaction)
        .await?;
        if let Some((id,)) = already_placed {
            if let Some(fence) = attempt {
                super::jobs::verify_attempt_in_tx(&mut transaction, fence.job, fence.owner_epoch)
                    .await?;
            }
            transaction.commit().await?;
            return Ok((
                MembershipId::new(id)
                    .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
                false,
            ));
        }
    }
    let inserted: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO release_membership \
         (public_id, release_id, track_id, disc_number, position, is_addition, \
          display_title, source_edition) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (release_id, disc_number, position) DO NOTHING RETURNING id",
    )
    .bind(PublicId::<kind::Membership>::generate().as_uuid())
    .bind(membership.release_id.raw())
    .bind(track_id.raw())
    .bind(disc)
    .bind(position)
    .bind(is_addition)
    .bind(membership.display_title.map(DisplayText::as_str))
    .bind(membership.source_edition)
    .fetch_optional(&mut *transaction)
    .await?;
    let result = if let Some((id,)) = inserted {
        (
            MembershipId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            true,
        )
    } else {
        let existing: Option<(i64, i64)> = sqlx::query_as(
            "SELECT id, track_id FROM release_membership \
             WHERE release_id = $1 AND disc_number = $2 AND position = $3",
        )
        .bind(membership.release_id.raw())
        .bind(disc)
        .bind(position)
        .fetch_optional(&mut *transaction)
        .await?;
        let (id, existing_track) = existing.ok_or_else(|| {
            StoreError::InvalidInput("membership conflict without an existing row".to_owned())
        })?;
        if existing_track != track_id.raw() {
            return Err(StoreError::MembershipPositionTaken {
                release_id: membership.release_id.raw(),
                disc_number: disc,
                position,
            });
        }
        (
            MembershipId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            false,
        )
    };
    if let Some(fence) = attempt {
        super::jobs::verify_attempt_in_tx(&mut transaction, fence.job, fence.owner_epoch).await?;
    }
    transaction.commit().await?;
    Ok(result)
}

/// The Track currently holding one membership slot, if any.
///
/// ADR-0052: the ingestion pipeline uses this point-read to detect that an
/// observation's `(release, disc, position)` slot is held by a different
/// canonical Track before it commits or publishes, so the variant conflict
/// enters the review queue instead of hard-failing the job.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for out-of-range disc/position or a
/// corrupt row key, and [`StoreError`] for database failure.
pub async fn membership_occupant(
    pool: &PgPool,
    membership: &MembershipInput<'_>,
) -> Result<Option<TrackId>, StoreError> {
    let disc = i16::try_from(membership.disc.get())
        .map_err(|_| StoreError::InvalidInput("disc number out of storage range".to_owned()))?;
    let position = i16::try_from(membership.position.get())
        .map_err(|_| StoreError::InvalidInput("position out of storage range".to_owned()))?;
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT track_id FROM release_membership \
         WHERE release_id = $1 AND disc_number = $2 AND position = $3",
    )
    .bind(membership.release_id.raw())
    .bind(disc)
    .bind(position)
    .fetch_optional(pool)
    .await?;
    row.map(|(id,)| TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string())))
        .transpose()
}

/// ADR-0056: canonical Track ids currently committed to one release.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn release_track_ids(
    pool: &PgPool,
    release_id: ReleaseId,
) -> Result<Vec<i64>, StoreError> {
    let rows: Vec<(i64,)> =
        sqlx::query_as("SELECT track_id FROM release_membership WHERE release_id = $1")
            .bind(release_id.raw())
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// ADR-0056/ADR-0059: quality inputs of a Track's preferred asset, for
/// variant-conflict and same-slot audio comparison.
///
/// The stored `media_format` is the *published* format, so a normalized
/// lossless source appears as `mp3`. `source_lineage` preserves the measured
/// source classification and is what distinguishes "normalized from FLAC" from
/// a genuinely lossy MP3 at the same stored bitrate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackAssetQuality {
    /// The preferred asset's key.
    pub asset_id: MediaAssetId,
    /// Stored/published media format of the preferred asset.
    pub media_format: String,
    /// Measured source lineage (`verified_lossless`, `verified_encoded`, ...).
    pub source_lineage: Option<String>,
    /// Nominal stored bitrate in kbps (0 when unknown).
    pub bitrate_kbps: i32,
    /// Stored sample rate in Hz (0 when unknown).
    pub sample_rate_hz: i32,
}

/// ADR-0056/ADR-0059: quality inputs of a Track's preferred asset.
///
/// # Errors
/// Returns [`StoreError`] for database failure.
pub async fn track_asset_quality(
    pool: &PgPool,
    track_id: i64,
) -> Result<Option<TrackAssetQuality>, StoreError> {
    let row = sqlx::query_as::<
        _,
        (
            i64,
            Option<String>,
            Option<String>,
            Option<i32>,
            Option<i32>,
        ),
    >(
        "SELECT a.id, a.media_format, a.source_lineage, a.bitrate_kbps, a.sample_rate_hz \
             FROM track t JOIN media_asset a ON a.id = t.preferred_asset_id \
             WHERE t.id = $1",
    )
    .bind(track_id)
    .fetch_optional(pool)
    .await?;
    row.map(|(asset_id, format, lineage, bitrate, rate)| {
        Ok(TrackAssetQuality {
            asset_id: MediaAssetId::new(asset_id)
                .map_err(|error| StoreError::InvalidInput(error.to_string()))?,
            media_format: format.unwrap_or_default(),
            source_lineage: lineage,
            bitrate_kbps: bitrate.unwrap_or(0),
            sample_rate_hz: rate.unwrap_or(0),
        })
    })
    .transpose()
}

/// ADR-0056: publish a verified asset for an existing Track and make it the
/// preferred asset. This is the slot-replacement primitive: unlike
/// `commit_track` it never writes a membership, and unlike its adopt-if-unset
/// rule it does replace an incumbent preferred asset. The displaced asset
/// loses its only Track reference and is reclaimed by the orphan-object path.
///
/// # Errors
/// Returns [`StoreError::InvalidInput`] for unusable keys, [`StoreError`] for
/// database failure.
#[allow(clippy::too_many_lines)] // one transaction boundary, kept visible as one unit
pub async fn swap_preferred_asset(
    pool: &PgPool,
    track_id: i64,
    asset: &AssetFacts<'_>,
    location: &LocationInput<'_>,
    source_digest: Option<&str>,
    attempt: Option<AttemptFence>,
) -> Result<(MediaAssetId, bool), StoreError> {
    let mut transaction = pool.begin().await?;
    // Fast, non-blocking rejection for an already-replaced attempt, mirroring
    // `commit_track`. The authoritative check is repeated at the commit
    // boundary below.
    if let Some(fence) = attempt
        && !super::jobs::owns_attempt(pool, fence.job, fence.owner_epoch).await?
    {
        return Err(StoreError::StaleAttempt);
    }
    let inserted_asset: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO media_asset \
         (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format, \
          sample_rate_hz, channel_count, duration_ms, bitrate_kbps, source_lineage, \
          published_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now()) \
         ON CONFLICT (track_id, digest_algorithm, content_digest) DO NOTHING \
         RETURNING id",
    )
    .bind(PublicId::<kind::MediaAsset>::generate().as_uuid())
    .bind(track_id)
    .bind(asset.digest_algorithm)
    .bind(asset.content_digest)
    .bind(asset.byte_size)
    .bind(asset.media_format)
    .bind(asset.sample_rate_hz)
    .bind(asset.channel_count)
    .bind(asset.duration_ms)
    .bind(asset.bitrate_kbps)
    .bind(asset.source_lineage)
    .fetch_optional(&mut *transaction)
    .await?;
    let created_asset = inserted_asset.is_some();
    let asset_id: i64 = if let Some((id,)) = inserted_asset {
        id
    } else {
        let existing: Option<(i64, i64, String)> = sqlx::query_as(
            "SELECT id, track_id, lifecycle_state FROM media_asset \
             WHERE track_id = $1 AND digest_algorithm = $2 AND content_digest = $3",
        )
        .bind(track_id)
        .bind(asset.digest_algorithm)
        .bind(asset.content_digest)
        .fetch_optional(&mut *transaction)
        .await?;
        let (id, owning_track, lifecycle) =
            existing.ok_or_else(|| StoreError::InvalidInput("asset conflict".to_owned()))?;
        if owning_track != track_id || lifecycle != "available" {
            transaction.rollback().await?;
            return Err(StoreError::DuplicateAsset {
                digest_algorithm: asset.digest_algorithm.to_owned(),
                content_digest: asset.content_digest.to_owned(),
            });
        }
        id
    };
    if let Some(source_digest) = source_digest
        && source_digest != asset.content_digest
    {
        sqlx::query(
            "INSERT INTO media_asset_source_digest \
             (media_asset_id, digest_algorithm, source_digest) VALUES ($1, $2, $3) \
             ON CONFLICT (media_asset_id, digest_algorithm, source_digest) DO NOTHING",
        )
        .bind(asset_id)
        .bind(asset.digest_algorithm)
        .bind(source_digest)
        .execute(&mut *transaction)
        .await?;
    }
    let inserted_location = sqlx::query(
        "INSERT INTO asset_location \
         (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch) \
         VALUES ($1, $2, $3, $4, 'staged', $5, $6) \
         ON CONFLICT (asset_id, generation) DO NOTHING",
    )
    .bind(asset_id)
    .bind(location.volume_id)
    .bind(location.relative_path)
    .bind(location.byte_size)
    .bind(location.generation)
    .bind(location.owner_epoch)
    .execute(&mut *transaction)
    .await?;
    if inserted_location.rows_affected() > 0 {
        sqlx::query(
            "UPDATE asset_location SET state = 'verified', verified_at = now(), \
             published_at = COALESCE(published_at, now()) \
             WHERE asset_id = $1 AND generation = $2 AND state = 'staged'",
        )
        .bind(asset_id)
        .bind(location.generation)
        .execute(&mut *transaction)
        .await?;
    }
    sqlx::query("UPDATE track SET preferred_asset_id = $1, updated_at = now() WHERE id = $2")
        .bind(asset_id)
        .bind(track_id)
        .execute(&mut *transaction)
        .await?;
    if let Some(fence) = attempt {
        super::jobs::verify_attempt_in_tx(&mut transaction, fence.job, fence.owner_epoch).await?;
    }
    transaction.commit().await?;
    Ok((
        MediaAssetId::new(asset_id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        created_asset,
    ))
}

/// Read a canonical Track reference by key.
///
/// # Errors
/// Returns [`StoreError::NotFound`] when the Track is absent/retired.
pub async fn track_ref(
    pool: &PgPool,
    track: TrackId,
) -> Result<super::catalog::TrackRef, StoreError> {
    let row: Option<(i64, Uuid, String)> = sqlx::query_as(
        "SELECT id, public_id, title FROM track WHERE id = $1 AND retired_at IS NULL",
    )
    .bind(track.raw())
    .fetch_optional(pool)
    .await?;
    let (id, public_id, title) = row.ok_or(StoreError::NotFound)?;
    Ok(super::catalog::TrackRef {
        id: TrackId::new(id).map_err(|error| StoreError::InvalidInput(error.to_string()))?,
        public_id: PublicId::from_uuid(public_id),
        title,
    })
}
