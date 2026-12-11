# Melodee

[![API release baseline](https://img.shields.io/badge/API-1.7.0-blue)](openapi/v1/openapi.json)
[![Design baseline](https://img.shields.io/badge/design-0.2.0-lightgrey)](design/DOCUMENT-VALIDATION.md)
[![License: MIT](https://img.shields.io/badge/license-MIT-green)](LICENSE)

**API release baseline:** 1.7.0

**Design baseline:** 0.2.0 (November 29, 2026, America/Chicago)
**Status:** Accepted product and architectural direction, with detailed design contracts and explicit implementation validation gates. The API `1.7.0` release (legacy artwork capture, fully-ingested directory cleanup and fair bounded auto-ingest scans) is owner-authorized for production deployment (2026-12-11); the `1.0.0` baseline and the intervening candidates and releases are preserved history. The design package identity remains 0.2.0.

Melodee is being redesigned around **Canonical Music Architecture (CMA)**: one Artist identity, one identity for each distinct Track, and Releases that reference those Tracks. A later remaster can improve a Track's preferred media without changing the Track, its favorites, or its playlist references. A greatest-hits Release can reference existing Tracks and add exclusive Tracks without requiring duplicate audio files.

MQS (Melodee Quality Score) evaluates mandatory validation, metadata quality and audio quality independently of Track identity. Statistics & Reporting captures meaningful outcomes from the first implementation slice, so growth, reconciliation, quality, listening, storage and operations are measurable without unbounded database telemetry.

This package is the implementation reference for the greenfield redesign. It captures the decisions from the design conversation, explains their consequences, defines observable acceptance criteria, and sequences implementation so the highest-risk assumptions are proved early. The `melodee-api` repository also contains the working headless service described under [Implementation status](#implementation-status).

## Implementation status

Current authorized work, implementation coverage and remaining qualification are recorded in [the master completion audit](design/evidence/implementation/master-completion-audit.md), the [release-baseline report](design/evidence/implementation/release-baseline-1.0.0.md) and the [independent-review remediation report](design/evidence/implementation/remediation-1.0.1.md). S0–S5 implementation and automated verification are complete for the independently executable scope. The API is **not production-ready**: real-world qualification, production-like restore/upgrade, media-tool licence review and an independent security review remain open, and S6-04/S6-05 stay on HOLD.

## Read first

| Document | Purpose |
|---|---|
| [Design overview](design/OVERVIEW.md) | Product model, ecosystem, scope, and the reasoning behind the restart |
| [Decisions](design/DECISIONS.md) | Settled choices, superseded alternatives, and change discipline |
| [Glossary](design/GLOSSARY.md) | Authoritative Artist, Release, Track, credit, and storage terminology |
| [Product requirements](design/PRD.md) | Numbered requirements and production cutover scope |
| [Technical specification](design/SPEC.md) | Architecture boundaries and detailed specification index |
| [Implementation plan](design/IMPLEMENTATION.md) | Dependency-ordered delivery slices and exit gates |
| [Acceptance criteria](design/ACCEPTANCE.md) | Required observable outcomes, including failure and concurrency cases |
| [Validation register](design/VALIDATION.md) | Bounded unresolved implementation decisions, evidence required, and deadline gates |
| [Contributor instructions](AGENTS.md) | Rules future contributors and coding agents must preserve |
| [Architecture diagrams](design/MELODEE-DIAGRAMS.md) | Editable Mermaid diagrams of the ecosystem and workflows |
| [Start development](design/START-HERE.md) | S0 bootstrap and first work packets; explicit exit gates |

## Detailed architecture

| Document | Main subjects |
|---|---|
| [01 Catalog](design/architecture/01-catalog.md) | Identity, credits, canonical and Virtual Releases, normalization, merge and split |
| [02 Query and playlists](design/architecture/02-query-and-playlists.md) | Search, MQL, genres, favorites, concert playlists, import and export |
| [03 Storage and media](design/architecture/03-storage-and-media.md) | Multiple Storage Volumes, audio, artwork, caching, publication, recovery |
| [04 Ingestion and metadata](design/architecture/04-ingestion-and-metadata.md) | Duplicate detection, decision evidence, provider orchestration, optional AI |
| [05 Jobs and operations](design/architecture/05-jobs-and-operations.md) | Scheduling, concurrency, Telegram, logging, backup, restore, upgrades |
| [06 Authentication and security](design/architecture/06-auth-and-security.md) | Native authentication, separate auth UI, sessions, compatibility credentials |
| [07 API and clients](design/architecture/07-api-and-clients.md) | Headless API contracts, applications, compatibility, sharing, playback events |
| [08 Migration](design/architecture/08-migration.md) | Historical state, evidence resolution, repeatable imports, production transition |
| [09 MQS](design/architecture/09-mqs.md) | Required validation, evidence flags, deterministic quality, preferred audio and legacy field mapping |
| [10 Statistics and reporting](design/architecture/10-statistics-and-reporting.md) | Metric definitions, source capture, replay safety, reporting, privacy and retention |

The [architecture decision records](../design/ADR/README.md) preserve rationale. The [reference analysis](design/evidence/REFERENCE-ANALYSIS.md) records what the supplied files establish and what they cannot establish. [Technical sources](design/SOURCES.md) identify the official protocol and provider references. The [document validation report](design/DOCUMENT-VALIDATION.md) records checks on this package; application behavior remains to be implemented and tested.

## Implementation status

The repository contains the implemented Canonical Music Architecture backend at
the API **1.1.0** remediation candidate for the 1.0.0 release baseline. It is not a production service. It contains:

* a headless Rust/PostgreSQL service with typed configuration, stderr text/JSON
  logs and `GET /healthz`;
* the Catalog schema and domain contracts for Artist, Release, Track, structured
  credits, membership, immutable media assets and canonical favorites;
* media inspection, full-decode verification, preserve-existing-MP3 /
  normalize-to-320-CBR-48 kHz policy, atomic publication and Chromaprint
  fingerprint evidence stored outside the database;
* durable jobs, replay-safe reporting capture, bounded stage metrics and a
  review queue;
* an end-to-end CMA/MQS ingestion pipeline with bounded local source discovery
  (embedded tags plus CUE/NFO/M3U/SFV evidence), duplicate-safe identity
  resolution, admission gating and original/reissue/delta/Virtual Release tests;
* a secured native API v1 (enabled when a database URL is configured) for
  authenticated browse/search/detail, account favorites, direct range streaming
  with immutable asset revisions and an idempotent play-event contract;
* editorial correction primitives: scoped field/asset locks, negative/positive
  match decisions, and an audited Track merge/split that preserves favorites,
  assets, credits, preferred references and listening events;
* multi-volume storage primitives: priority/free-space placement, atomic asset
  reclamation, recoverable copy→verify→switch→reclaim moves between physical
  volumes, and capability-gated volume/move administration;
* metadata-provider contracts: validated versioned local snapshots, normalized
  cache/budgets and scoped editor decisions (real provider adapters and artwork
  remain qualification work);
* operational job controls: capability-gated per-type pause/concurrency/priority
  policies, coalesced interval schedules, cancellation/retry, a lease-heartbeat
  worker runtime with Reassess/Cleanup/Report/Publish/Probe/Reconcile and native
  Ingest/Normalize handlers, and SSE progress snapshots;
* capability-gated editorial review/correction API: review resolution, field and
  asset locks, scoped match decisions, aliases, audited merge/split and
  conditional Release classification, versioned correction export/import and a
  legacy C# Track field inventory and bounded no-write export preview, ordered
  ingestion/source alias scopes, with
  merge journals exported as review-only
  evidence, with
  ingestion applying curated `ingestion`-scoped aliases before exact-name
  resolution;
* catalog/storage/ingestion reports with idempotent UTC-day rollups,
  coverage/version/watermark and bounded JSON/CSV exports, plus live provider,
  job/operations and quality/admission summaries (MQS coverage explicitly shown
  current/partial/missing, revisioned MQS/AQS assessments with measured source
  lineage are persisted with a
  bounded reassessment endpoint/handler, a deterministic reference calibration
  harness, scheduled report-rollup jobs, immutable
  report snapshots, a served OpenAPI 3.1 contract with live-response schema
  validation, per-response report
  timing with guarded 40K/600K/contention synthetic rehearsals, a guarded 100-cover
  derivative rehearsal, read-only legacy reconciliation, allowlisted provider
  artwork acquisition with bounded retry, circuit administration and derivative
  cache-budget eviction, an
  authoritative served OpenAPI 3.1 contract `1.1.0`, explicit reporting
  range/timezone parameters, CSV parity and bounded rollup/snapshot retention);
* administrative job and Storage Asset inventories, review-evidence detail and
  notification status; bounded Telegram delivery; session refresh with 15-minute
  access and 90-day family lifetime;
* a browser/native session boundary (ADR-0015): browsers receive only `HttpOnly`
  cookies with CSRF protection, native clients keep opaque bearers; passkey
  discoverable sign-in and passkey recent-auth step-up; native Google sign-in
  through a one-time nonce; public authentication capability discovery; a local
  one-time installation bootstrap; administrative account lifecycle with
  enable/disable, capability grants and session revocation;
* canonical listener state (independent favorite/rating/dislike facts, playback
  preferences, a closed ID3-128-plus-Christmas genre registry with controlled
  aliases and bounded autoplay selection) and a server-owned MQL/1 query language
  with a typed registry, positioned validation errors and parameterized
  execution; static, dynamic and concert playlists with stable occurrence identity,
  revisioned mutations, idempotent import modes and revision-bound export;
  qualified-play listening history, recently played Tracks and timezone-aware
  listening totals and charts; portable user-state export/import with digest-bound
  preview/apply plans, reviewable unresolved legacy references and a durable
  `ImportState` job; explicit expiring revocable public shares with digest-only
  tokens and scope-limited ranged streaming; a container-first deployment
  candidate with schema preflight, bounded metrics and extended retention;
  in-app notifications with channel subscriptions, severity filtering, aggregation
  and email/Telegram delivery status; OpenSubsonic and music-only Jellyfin
  compatibility adapters over the shared canonical services; synthetic
  S4/S5/S6 benchmarks with published 40K/150K/600K results and a
  separate-process resource probe;
* bounded subprocess output/timeouts across ffmpeg, ffprobe, fpcalc, DecentDB and
  capacity probes;
* an optional candidate-bound AIR decision boundary (strict schema, timeout,
  advisory only);
* revisioned artwork with precomputed square derivatives, immutable cached URLs
  and bounded derivative-revision pruning;
* durable authentication sessions with digest-only tokens, rotating families,
  replay-triggered revocation, scoped automation credentials and one-time
  magic-link sign-in with contact enrollment/verification, SMTP delivery,
  recent-auth step-up, session/device revocation, compact auth events, one-time
  email recovery and validated external-identity linking (provider enrollment and
  security review remain).

The separate Auth UI and melodee-cli repositories implement browser approval and
CLI authentication/administration; this repository does not contain those UIs.
There is no compatibility adapter, container image or production deployment in
this package. Packet evidence is
under [`design/evidence/implementation/`](design/evidence/implementation/), the
resumable cursor is [the implementation status](design/IMPLEMENTATION-STATUS.md),
and verified commands are in [developing the API](docs/development.md). Validation
gates remain partial or open; the status register records which. Real-library,
NAS, provider, device/client, sustained-endurance and independent-security
qualification remain open. Production cutover and public exposure are not
authorized.

## How to interpret authority

**Accepted decisions** reflect the user's expressed choices and approved direction. They include the nomenclature, CMA, the binary-data prohibition, physical Storage Volumes, stack separation, preservation of the existing clients, Telegram in Core, and job concurrency controls. They are requirements, not options for an implementer to revisit casually.

**Design contracts** turn that direction into concrete behavior, boundaries, failure handling, and invariants. They are the starting specification for implementation. A technical adjustment must preserve the accepted requirements and record its reasoning. These documents do not claim that every schema column, endpoint spelling, timeout, or library version has been separately approved or implemented.

**Validation gates** name the remaining decisions that need a prototype, measured result, security review, or provider-contract review. A gate blocks its dependent implementation or release; it does not make the whole redesign uncertain. Numeric examples are illustrative unless explicitly marked as a committed acceptance threshold.

The user's later instructions take precedence. Within this baseline, the decision register and product requirements govern; the detailed specifications explain them; the implementation plan determines sequencing. Reference files describe historical data and do not override the new design.

## Package conventions

- `design/` contains product and engineering design, evidence, acceptance, and implementation planning.
- `docs/` is reserved for user-facing documentation. Its index identifies the guides to write as working behavior becomes available.
- External protocol field names and historical filenames retain their original spelling only where necessary to describe a boundary or source. Native Melodee terminology is Artist, Release, and Track.
- Source exports containing account or credential information are not reproduced in this package. The included analysis contains aggregate evidence and design implications.
- Version 0.1.0 established the baseline; 0.2.0 incorporates MQS and reporting-by-design, including the diagram companion. Future revisions update the changelog, affected requirements, decision records, and acceptance coverage together.

