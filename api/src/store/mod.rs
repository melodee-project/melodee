//! PostgreSQL persistence for the Catalog contracts.
//!
//! Only `melodee-api` talks to PostgreSQL. The domain crate owns the vocabulary
//! and invariants; this module maps them onto the forward migrations in
//! `migrations/` and keeps every statement parameterized.
//!
//! # Not yet wired into the server
//!
//! S0-02 establishes the schema and the proven access paths. The HTTP service
//! still serves liveness only: there is no Catalog endpoint, no readiness probe,
//! and startup does not require a database. Wiring the pool into the service is
//! S1-05 work, once there is an authorized contract to serve.

pub mod accounts;
pub mod artist_alias;
pub mod artist_merge;
pub mod artist_relationships;
pub mod artwork_identity;
pub mod artwork_search;
pub mod artworks;
pub mod auto_ingest;
pub mod bootstrap;
pub mod catalog;
pub mod catalog_repair;
pub mod charts;
pub mod community_sharing;
pub mod compat;
pub mod correction;
pub mod curation_collection;
pub mod curations;
pub mod deletion;
pub mod editing;
pub mod favorites;
pub mod fingerprint;
pub mod history;
pub mod ingest;
pub mod invitations;
pub mod janitor;
pub mod jobs;
pub mod legacy;
pub mod listener;
pub mod merge_history;
pub mod migrate;
pub mod now_playing;
pub mod operations;
pub mod pins;
pub mod playlist_evaluations;
pub mod playlist_imports;
pub mod playlists;
pub mod portability;
pub mod profile;
pub mod provider_circuit;
pub mod public_profile;
pub mod quality;
pub mod query;
pub mod release_alias;
pub mod release_merge;
pub mod reporting;
pub mod reports;
pub mod review;
pub mod shares;
pub mod storage;
pub mod tags;

use sqlx::PgPool;

/// Failure reasons for catalog storage operations.
#[derive(Debug)]
pub enum StoreError {
    /// The database rejected a statement or the connection failed.
    Database(sqlx::Error),
    /// The embedded migration set could not be applied.
    Migration(migrate::MigrationError),
    /// Input failed domain validation; the message names the field, never a
    /// provider payload.
    InvalidInput(String),
    /// Name-based resolution found more than one evidenced candidate.
    AmbiguousArtist {
        /// The normalized candidate key that was ambiguous.
        name_key: String,
        /// Number of candidates found (bounded detail is logged separately).
        candidates: usize,
    },
    /// The same scoped alias already exists for this Artist.
    AliasAlreadyExists,
    /// The same scoped alias already exists for this Release.
    ReleaseAliasAlreadyExists,
    /// Another Artist already owns this accepted external identity.
    ExternalIdentifierConflict {
        /// Provider namespace.
        namespace: String,
        /// Provider identifier value.
        value: String,
    },
    /// Another membership occupies this Release/disc/position.
    MembershipPositionTaken {
        /// Release key.
        release_id: i64,
        /// Disc number.
        disc_number: i16,
        /// Position.
        position: i16,
    },
    /// Another credit already occupies this role/position or Artist/role slot.
    CreditConflict,
    /// The asset does not belong to the Track, so it cannot become preferred.
    AssetNotOwnedByTrack,
    /// Identical content is already registered as a media asset.
    DuplicateAsset {
        /// Digest algorithm identifier.
        digest_algorithm: String,
        /// Hex digest of the duplicated content.
        content_digest: String,
    },
    /// The reserved system Artist cannot be merged, redirected or deleted.
    ReservedArtistProtected,
    /// An Artist still owns Releases and the caller did not request their deletion.
    ArtistHasReleases {
        /// Number of Releases whose main Artist is the target.
        releases: i64,
    },
    /// A redirect would create a loop.
    RedirectCycle,
    /// The catalog commit no longer belongs to the current job attempt.
    StaleAttempt,
    /// A different effect already owns this operation generation.
    EffectConflict {
        /// Public identifier of the already-committed effect.
        existing_effect: String,
    },
    /// More than one Track shares the candidate title/performance-Artist scope.
    /// A new Track is not created; the case belongs in review.
    TrackAmbiguous {
        /// Number of candidates found (bounded detail is logged separately).
        candidates: usize,
    },
    /// An active editorial lock already protects this field/asset.
    LockConflict {
        /// The affected scope, e.g. `track.title`.
        scope: String,
    },
    /// An optimistic revision did not match the current row.
    RevisionConflict {
        /// Affected resource.
        scope: String,
    },
    /// The entity is in a state that does not permit this operation.
    InvalidState {
        /// Entity kind.
        entity: &'static str,
        /// Current state.
        state: String,
    },
    /// The asset's lifecycle state does not accept new references.
    AssetNotAvailable {
        /// Current lifecycle state.
        state: String,
    },
    /// A merge/split request is not eligible in the current state.
    MergeNotEligible {
        /// Stable explanation.
        reason: String,
    },
    /// A different fingerprint payload is already recorded for this asset and
    /// algorithm; changing evidence is a reviewable conflict, not an upsert.
    FingerprintConflict {
        /// Asset key.
        media_asset_id: i64,
        /// Algorithm identifier.
        algorithm: String,
    },
    /// One asset generation is already recorded at another stored path.
    LocationConflict {
        /// The already-recorded relative path.
        existing_path: String,
    },
    /// The change would leave no usable account administrator.
    LastAdministrator,
    /// An active account already uses the proposed normalized display name.
    AccountExists {
        /// The normalized display name that is already in use.
        display_name: String,
    },
    /// The referenced canonical row does not exist.
    NotFound,
}

impl StoreError {
    /// A stable, log-safe reason code for this failure.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Database(_) => "store.database",
            Self::Migration(_) => "store.migration",
            Self::InvalidInput(_) => "store.invalid_input",
            Self::AmbiguousArtist { .. } => "store.artist.ambiguous",
            Self::AliasAlreadyExists => "store.artist_alias.duplicate",
            Self::ReleaseAliasAlreadyExists => "store.release_alias.duplicate",
            Self::ExternalIdentifierConflict { .. } => "store.external_identifier.conflict",
            Self::MembershipPositionTaken { .. } => "store.membership.position_taken",
            Self::CreditConflict => "store.credit.conflict",
            Self::AssetNotOwnedByTrack => "store.asset.track_mismatch",
            Self::DuplicateAsset { .. } => "store.asset.duplicate",
            Self::ReservedArtistProtected => "store.artist.reserved",
            Self::ArtistHasReleases { .. } => "store.artist.has_releases",
            Self::RedirectCycle => "store.redirect.cycle",
            Self::StaleAttempt => "store.attempt.stale",
            Self::EffectConflict { .. } => "store.effect.conflict",
            Self::TrackAmbiguous { .. } => "store.track.ambiguous",
            Self::LockConflict { .. } => "store.lock.conflict",
            Self::RevisionConflict { .. } => "store.revision.conflict",
            Self::InvalidState { .. } => "store.invalid_state",
            Self::AssetNotAvailable { .. } => "store.asset.not_available",
            Self::MergeNotEligible { .. } => "store.merge.not_eligible",
            Self::FingerprintConflict { .. } => "store.fingerprint.conflict",
            Self::LocationConflict { .. } => "store.location.conflict",
            Self::LastAdministrator => "store.account.last_administrator",
            Self::AccountExists { .. } => "store.account.exists",
            Self::NotFound => "store.not_found",
        }
    }
}

impl core::fmt::Display for StoreError {
    #[allow(clippy::too_many_lines)] // one stable reason per variant, kept together
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Database(error) => write!(formatter, "database error: {error}"),
            Self::Migration(error) => write!(formatter, "migration error: {error}"),
            Self::InvalidInput(detail) => write!(formatter, "invalid input: {detail}"),
            Self::AmbiguousArtist {
                name_key,
                candidates,
            } => write!(
                formatter,
                "{candidates} Artists share the candidate key {name_key:?}; resolution requires \
                 evidence, not a guess"
            ),
            Self::AliasAlreadyExists => {
                formatter.write_str("this Artist already has that alias in this scope")
            }
            Self::ReleaseAliasAlreadyExists => {
                formatter.write_str("this Release already has that alias in this scope")
            }
            Self::ExternalIdentifierConflict { namespace, value } => write!(
                formatter,
                "external identity {namespace}:{value} is already accepted for another Artist"
            ),
            Self::MembershipPositionTaken {
                release_id,
                disc_number,
                position,
            } => write!(
                formatter,
                "Release {release_id} disc {disc_number} position {position} is already occupied"
            ),
            Self::CreditConflict => {
                formatter.write_str("credit slot or Artist/role pair is already occupied")
            }
            Self::AssetNotOwnedByTrack => {
                formatter.write_str("the media asset belongs to a different Track")
            }
            Self::DuplicateAsset {
                digest_algorithm,
                content_digest,
            } => write!(
                formatter,
                "content {digest_algorithm}:{content_digest} is already a registered media asset"
            ),
            Self::ReservedArtistProtected => {
                formatter.write_str("the reserved system Artist cannot participate in a merge")
            }
            Self::ArtistHasReleases { releases } => write!(
                formatter,
                "the Artist still owns {releases} Release(s); request their deletion first"
            ),
            Self::RedirectCycle => formatter.write_str("the identity redirect would create a loop"),
            Self::StaleAttempt => {
                formatter.write_str("the job attempt no longer owns the catalog commit")
            }
            Self::EffectConflict { existing_effect } => write!(
                formatter,
                "this operation generation already committed effect {existing_effect}"
            ),
            Self::LockConflict { scope } => {
                write!(
                    formatter,
                    "an active editorial lock already protects {scope}"
                )
            }
            Self::RevisionConflict { scope } => {
                write!(
                    formatter,
                    "{scope} was changed by another request; refresh and retry"
                )
            }
            Self::InvalidState { entity, state } => {
                write!(
                    formatter,
                    "the {entity} is {state} and cannot perform this operation"
                )
            }
            Self::AssetNotAvailable { state } => {
                write!(
                    formatter,
                    "the media asset is {state} and cannot accept a new reference"
                )
            }
            Self::MergeNotEligible { reason } => {
                write!(formatter, "merge/split is not eligible: {reason}")
            }
            Self::TrackAmbiguous { candidates } => write!(
                formatter,
                "{candidates} Tracks share the candidate title/Artist scope; resolution requires \
                 evidence, not a new identity"
            ),
            Self::FingerprintConflict {
                media_asset_id,
                algorithm,
            } => write!(
                formatter,
                "asset {media_asset_id} already has different {algorithm} fingerprint evidence"
            ),
            Self::LocationConflict { existing_path } => write!(
                formatter,
                "this asset generation is already recorded at {existing_path}"
            ),
            Self::LastAdministrator => {
                formatter.write_str("the change would leave no usable account administrator")
            }
            Self::AccountExists { display_name } => {
                write!(formatter, "an active account already uses {display_name:?}")
            }
            Self::NotFound => formatter.write_str("referenced canonical row does not exist"),
        }
    }
}

impl core::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            Self::Migration(error) => Some(error),
            _ => None,
        }
    }
}

impl From<melodee_domain::artist::ArtistError> for StoreError {
    fn from(error: melodee_domain::artist::ArtistError) -> Self {
        Self::InvalidInput(error.to_string())
    }
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<migrate::MigrationError> for StoreError {
    fn from(error: migrate::MigrationError) -> Self {
        Self::Migration(error)
    }
}

/// PostgreSQL constraint names the store maps to typed failures.
pub(crate) mod constraints {
    /// `artist_alias_scoped_unique`
    pub const ARTIST_ALIAS_SCOPED_UNIQUE: &str = "artist_alias_scoped_unique";
    /// `release_alias_scoped_unique`
    pub const RELEASE_ALIAS_SCOPED_UNIQUE: &str = "release_alias_scoped_unique";
    /// `artist_external_accepted_unique`
    pub const ARTIST_EXTERNAL_ACCEPTED_UNIQUE: &str = "artist_external_accepted_unique";
    /// `release_membership_position_unique`
    pub const MEMBERSHIP_POSITION_UNIQUE: &str = "release_membership_position_unique";
    /// `track_credit_slot_unique`
    pub const TRACK_CREDIT_SLOT_UNIQUE: &str = "track_credit_slot_unique";
    /// `track_credit_artist_role_unique`
    pub const TRACK_CREDIT_ARTIST_ROLE_UNIQUE: &str = "track_credit_artist_role_unique";
    /// `track_preferred_asset_same_track`
    pub const PREFERRED_ASSET_SAME_TRACK: &str = "track_preferred_asset_same_track";
}

/// A connection pool plus the schema version this binary expects.
#[derive(Debug, Clone)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    /// Connect to a PostgreSQL database.
    ///
    /// # Errors
    /// Returns [`StoreError::Database`] when the URL is invalid or unreachable.
    pub async fn connect(database_url: &str) -> Result<Self, StoreError> {
        Self::connect_with_max(database_url, 16).await
    }

    /// Connect with an explicit bounded pool size.
    ///
    /// # Errors
    /// Returns [`StoreError::Database`] when the URL is invalid, unreachable or
    /// the pool size is zero.
    pub async fn connect_with_max(
        database_url: &str,
        max_connections: u32,
    ) -> Result<Self, StoreError> {
        if max_connections == 0 || max_connections > 100 {
            return Err(StoreError::InvalidInput(
                "database pool size must be between 1 and 100".to_owned(),
            ));
        }
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    /// Wrap an existing pool (used by tests that create isolated databases).
    #[must_use]
    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The pool.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Apply every pending forward migration.
    ///
    /// The repository-owned runner records applied versions and hexadecimal
    /// checksums in `schema_migration`, so a changed migration file is an error
    /// rather than a silent divergence, and the ledger itself stores no binary
    /// column.
    ///
    /// # Errors
    /// Returns [`StoreError::Migration`] when a migration fails or a previously
    /// applied checksum differs.
    pub async fn apply_migrations(&self) -> Result<(), StoreError> {
        migrate::apply(&self.pool).await?;
        Ok(())
    }

    /// Whether the database answers a trivial query. This is the future readiness
    /// primitive; it is not exposed over HTTP in this packet.
    ///
    /// # Errors
    /// Returns [`StoreError::Database`] when the query fails.
    pub async fn ping(&self) -> Result<(), StoreError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }
}

/// Whether a database error was raised by one of these named constraints.
pub(crate) fn is_constraint(error: &sqlx::Error, names: &[&str]) -> bool {
    if let sqlx::Error::Database(database_error) = error
        && let Some(constraint) = database_error.constraint()
    {
        return names.contains(&constraint);
    }
    false
}
