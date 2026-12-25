//! Pure Melodee Catalog domain contracts.
//!
//! This crate owns the vocabulary and invariants that every other Melodee
//! component must agree on: canonical **Artist**, **Release**, and **Track**
//! identities, structured credits, Release membership, and redirect resolution.
//!
//! # Deliberate limits
//!
//! * No HTTP, database, filesystem, async-runtime, or authentication-client
//!   dependency. Persistence lives in `melodee-api`; adapters translate external
//!   protocol names at the boundary.
//! * No binary payload type. Nothing here can produce a file body, image, or
//!   fingerprint blob for persistence.
//! * Validated constructors. A value of [`text::DisplayText`],
//!   [`membership::TrackNumber`], or [`release::ReleaseYear`] cannot be built
//!   from an invalid source value, so "validate then forget" is not required.
//! * Identity is evidence-driven. [`text::search_key`] narrows candidate lookup;
//!   it never proves that two names denote the same Artist.
//!
//! # Layering
//!
//! `melodee-domain` is a leaf dependency. It must not depend on the application
//! crate; `tests/domain_layering.rs` in `melodee-api` asserts that the resolved
//! dependency graph of this crate contains no web, async-runtime, or database
//! crate.

#![forbid(unsafe_code)]

pub mod acclaim;
pub mod artist;
pub mod artist_relationship;
pub mod credit;
pub mod identity;
pub mod ids;
pub mod jobs;
pub mod membership;
pub mod public_id;
pub mod quality;
pub mod release;
pub mod reporting;
pub mod text;
pub mod track;

pub use acclaim::{
    AcclaimError, RankInput, RankedScore, Weight, competition_ranks, contribution_micros,
    format_micros, format_two_decimals, qualifies_for_top_percent,
};
pub use artist::{Artist, ArtistKind, VARIOUS_ARTISTS_DISPLAY_NAME, VARIOUS_ARTISTS_PUBLIC_ID};
pub use credit::{CreditPosition, CreditRole, TrackCredit, TrackCredits};
pub use identity::{RedirectError, resolve_redirect};
pub use ids::{ArtistId, CreditId, IdError, MediaAssetId, MembershipId, ReleaseId, TrackId};
pub use jobs::{JobKind, JobState, Lease, Limits, Scheduler};
pub use membership::{
    DiscNumber, MembershipIdentity, MembershipPlacement, ReleaseMembership, TrackNumber,
};
pub use public_id::{EntityKind, PublicId, kind};
pub use quality::{QualityPolicy, ReasonCode};
pub use release::{
    MainArtistId, Release, ReleaseAttribution, ReleaseClassification, ReleaseKind, ReleaseYear,
};
pub use reporting::{
    AggregationVisibility, AttemptId, AudioDisposition, CommittedEffects, CommunityAggregation,
    EffectId, EffectKey, IngestionOutcome, ListeningEvent, MembershipAction, MetadataEffect,
    MetricDefinition, OperationId, PlaybackEventKey, PrivacyClass, SourceGeneration,
    TerminalOutcome, Timestamp,
};
pub use text::{
    DisplayText, MAX_TITLE_CHARS, SEARCH_KEY_MAX_CHARS, SearchKey, TextError, search_key,
};
pub use track::Track;
