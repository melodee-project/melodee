//! Headless Melodee API service (greenfield Canonical Music Architecture redesign).
//!
//! This crate is deliberately small: S0-01 establishes the build, configuration,
//! logging, test and CI boundaries before any Catalog, authentication, ingestion
//! or persistence contract exists. See `design/S0-01-BOOTSTRAP.md` for the scope,
//! evidence and open gates.
//!
//! Boundaries that hold from the first commit:
//!
//! * No user interface is served from here. Admin and auth web applications are
//!   separately built and deployed (decisions D10, D11, D14).
//! * No binary object is ever stored in a database (decision D15). No persistence
//!   layer exists yet, so nothing in this crate can violate that rule.
//! * The process is driven by typed, validated configuration read from the
//!   environment, and it fails fast with an actionable message instead of
//!   guessing a value.
//! * Ordinary unit tests stay fast, deterministic and isolated from databases,
//!   networks, media tools and sleeps (decision D29, requirement ENG-02).
//!
//! From S0-02 the crate also owns Catalog persistence (`store`) over the forward
//! migrations in `migrations/`. The pure domain contracts live in the separate
//! `melodee-domain` crate, which has no web, async-runtime or database dependency.
//! Persistence and the Catalog services are wired into the versioned HTTP
//! surface; `/readyz` reports live PostgreSQL and Storage Volume readiness, and the
//! deterministic suites in `tests/` exercise the database, storage, media, job and
//! API boundaries.

#![forbid(unsafe_code)]

pub mod air;
pub mod artwork;
pub mod artwork_classification;
pub mod artwork_manager;
pub mod artwork_providers;
pub mod auth;
pub mod bootstrap_cli;
pub mod calibration;
pub mod cancel;
pub mod compat;
pub mod config;
pub mod corrections;
pub mod curations;
pub mod db_cli;
pub mod db_preflight;
pub mod genres;
pub mod http;
pub mod ingest;
pub mod job_handlers;
pub mod jobs_runtime;
pub mod legacy;
pub mod legacy_import;
pub mod mail;
pub mod media;
pub mod metadata;
pub mod metrics;
pub mod mql;
pub mod musicbrainz_mirror;
pub mod notify;
pub mod playlist;
pub mod provider_artwork;
pub mod storage;
pub mod storage_cli;
pub mod storage_lifecycle;
pub mod store;
pub mod subprocess;
pub mod telemetry;

pub use auth::{AuthError, SessionStore};
pub use config::{ConfigError, LogFormat, LogSettings, Settings};
pub use media::MediaError;
pub use storage::{StorageError, Volume};
pub use store::{Database, StoreError};
pub use telemetry::TelemetryError;
