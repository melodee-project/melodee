# Melodee technical specification

Melodee is a headless Rust service with PostgreSQL for structured metadata and filesystem storage for all binary objects. Separately built applications consume explicit APIs. The service is organized into internal modules/crates around Catalog, query, authentication, storage, ingestion/metadata, jobs, and compatibility boundaries.

This document governs how the detailed specifications fit together. It is not a final relational DDL, published OpenAPI document, or a claim that dependencies have already been selected and implemented.

## Service and application responsibilities

| Boundary | Owns | Must not own |
|---|---|---|
| Catalog domain | Identity, credits, Releases, memberships, reconciliation invariants | Provider-specific UI or physical file ownership inferred from Release membership |
| Query/MQL | Typed search semantics, safe query compilation, authorization-aware evaluation | Arbitrary client SQL or private state shared through result caches |
| Authentication | Accounts, credentials, sessions, native/protocol authorization hooks | Static web asset hosting inside the API or dependencies back into the API application crate |
| Storage/media | Object identity/location, immutable revisions, derivative recipes, safe publication and collection | Binary data inside PostgreSQL |
| Ingestion/metadata | Observations, evidence resolution, policy application, normalization orchestration, provider adapters | Uncoordinated entity creation or AI/provider authority over canonical state |
| MQS | Validation, evidence masks, metadata/audio assessment and reasons | Track-equivalence authority, unsafe score-only deletion or file ownership |
| Statistics/reporting | Metric definitions, source-capture contracts, bounded summaries and authorized queries | Independent truth store, unbounded DB telemetry or private cross-user exposure |
| Jobs/operations | Durable work, execution ownership, resource policy, progress, notifications, retention | A general event-sourcing platform or mandatory external broker |
| Native API | Contracts, permission enforcement, application orchestration | Business invariants duplicated independently from the domain |
| Compatibility adapters | External names, identifiers, authentication protocols, response shapes | A second Catalog or separate copies of favorites/history |
| Admin UI | Authorized editing, review, operational management | Listener-only access assumptions or direct database writes |
| Auth UI | Sign-in, enrollment, recovery, accounts/devices | Administrator-only deployment dependencies |
| Consumer clients/CLI | Playback, user interaction, authorized commands, contract adaptation | Hidden shared secrets or direct access to the server's Catalog database |

Exact crate splits should follow useful compile-time and ownership boundaries. Avoid an unnecessary crate per table. Shared interfaces carry only the capabilities needed to invert a dependency; they must not become an untyped service locator.

## Technology baseline and candidate tooling

The accepted stack and the candidate tooling are deliberately separate. Candidate names are an implementation shortlist from the design direction, not pinned dependencies or assertions of current license/support guarantees.

| Area | Baseline or candidate | Status and selection condition |
|---|---|---|
| Service language and structured persistence | Rust, PostgreSQL | Accepted |
| Admin application | TypeScript, React, Vite, Mantine, React Router v7 | Accepted; exact compatible versions validated at S0 |
| Auth application | Separate static application; reuse the admin web foundation where useful | Separation accepted; shared component/package choices remain implementation details |
| Android and desktop | Existing Kotlin Android application and React/Electron Meloamp | Retain/refactor accepted; update only dependencies/contracts required for the work |
| HTTP and async runtime | Axum, Tokio | Candidate shortlist; verify transport, shutdown, streaming and test integration |
| Data access and serialization | SQLx, Serde | Candidate shortlist; demonstrate migration/query ownership, scalar/object boundary and safe serialization |
| OpenAPI contracts | Utoipa or another validated contract generation approach | Candidate; prove schema correctness and compatibility with retained clients/tooling |
| CLI | Rust with Clap and Reqwest | Candidate; demonstrate API-only workflows, auth and scripting behavior |
| Media tools | FFmpeg/ffprobe, suitable audio fingerprinting such as Chromaprint | Candidate implementation tooling; qualify actual builds, formats, binary-free persistence and licensing |
| Local caching and logs | Bounded in-process cache such as Moka; structured tracing | Candidate; capacity, authorization and observability semantics govern selection |
| Search | PostgreSQL indexes and search first | Baseline starting point; add a separate engine only if measured requirements justify it |
| Local metadata snapshot | Configured MusicBrainz-derived decentdb data | Accepted input direction; converter/schema/version compatibility must be proved |
| Authentication libraries | Maintained OIDC, OAuth and WebAuthn implementations | Select through V06; no custom cryptography or assumed complete authorization-server implementation |

There is no mandatory Redis, message broker, object-store service, external identity service, or AI deployment in the baseline. Optional adapters must preserve operation when absent. Pin a supported release matrix and review direct/transitive licenses before shipping; the project's own license remains an explicit project decision.

## Cross-cutting contracts

**Identity.** A public canonical ID is stable within its instance namespace. A membership or playlist-entry ID is not a Track ID. Provider IDs have provider/entity namespaces. Track merges resolve old references through explicit redirects and retain a supported reversal/split path; caches and clients see revision changes. The ADR-0074 administrative Artist merge is the owner-accepted exception: it hard-deletes the source Artist and absorbed source Releases with no redirect, no reversal and no split, and its saved mapping report is the audit record. Do not generalize that exception to Track merge/split or automatic reconciliation. Cross-instance portability relies on mappings and evidence rather than assuming identical UUID strings identify identical content everywhere.

**Consistency.** PostgreSQL transactions protect related metadata effects. External work is checkpointed and idempotent. File publication, network requests, and PostgreSQL commits are not one atomic transaction. Every failure window must have a defined recovery owner. Correctness must hold across processes and restarts, not only within a single Tokio runtime.

**Authorization.** All Catalog operations, personal-state access, files, playback events, administrative controls, diagnostics, and share capabilities are authorized at the server boundary. Public sharing does not expose an unrestricted filesystem path or bypass user-state privacy. Cache keys and response validators preserve the relevant authorization context.

**Resource use.** Queue concurrency, resource permits, database pools, per-volume I/O, provider rates, subprocess counts, memory, and disk caches are jointly bounded. Background work yields capacity to playback. A high per-type setting cannot override a global limit or a provider's request-rate contract.

**Observability.** Each workflow has correlation, stage, attempt, stable reason codes, and timings. User-facing errors identify a recoverable action where possible. General logs are external to PostgreSQL; durable business effects use compact metadata/outbox records with consumer and retention rules.

**Quality.** Apply mandatory admission checks and deterministic MQS-M/AQS independently of identity resolution. Reconcile valid fields and preferred Media Assets separately under locks and revision checks. A new score does not prove a new Track or a physical improvement.

**Reporting by design.** Commit meaningful business outcomes with their logical effect IDs and source facts, then aggregate replay-safely; retain distinct metric grain, time, scope, coverage, units and policy revision. Capture starts with the earliest vertical slice; dashboards may follow. General operational metrics and logs stay separate from durable reporting facts.

**Data lifecycle.** Canonical state, retained provenance needed for corrections, authoritative media, derived caches, transient progress, retry inputs, and audit detail have distinct ownership and retention. "Temporary" does not mean disposable if the object is the only surviving copy of unprocessed content.

**Evolution.** Published contracts and persisted definitions have explicit schema versions and compatibility policy. Version-aware readers reject unsupported input usefully. Migrations, API evolution, MQL evolution, provider snapshot replacement, and cached-recipe changes each have a validation and rollback/recovery story.

## Detailed specifications

1. [Catalog](architecture/01-catalog.md): identity policy, conceptual schema, credits, Real/Virtual Releases, merges/splits.
2. [Query and playlists](architecture/02-query-and-playlists.md): search behavior, MQL, exclusions, personal state, concert playlists and portable definitions.
3. [Storage and media](architecture/03-storage-and-media.md): physical layout policy, immutable assets, images, audio, publication, stream safety and recovery.
4. [Ingestion and metadata](architecture/04-ingestion-and-metadata.md): readiness, candidate resolution, duplicate actions, provider control and AI.
5. [Jobs and operations](architecture/05-jobs-and-operations.md): durable work, administration, notifications, deployment and recovery.
6. [Authentication and security](architecture/06-auth-and-security.md): account model, protocols, credentials, protected objects and compatibility gates.
7. [API and clients](architecture/07-api-and-clients.md): application contracts, adapters, playback/reporting, charts and public sharing.
8. [Migration](architecture/08-migration.md): legacy evidence, identity mapping, reconciled listener state, staged cutover.
9. [MQS](architecture/09-mqs.md): required facts, compact masks, scoring, quality selection and reporting fields.
10. [Statistics and reporting](architecture/10-statistics-and-reporting.md): capture, definitions, aggregation, retention and authorized reports.

See [architecture diagrams](MELODEE-DIAGRAMS.md) for complementary visual contracts.

## Implementation artifacts to derive

Before building each dependent slice, derive the minimum concrete contract needed from these specifications: reviewed relational migrations and constraints; endpoint schemas and error contracts; a versioned MQL field registry; durable job-state transitions and resource accounting; storage publication/recovery state transitions; credential-flow threat model; adapter compatibility matrix; and a measured performance budget.

The [validation register](VALIDATION.md) names the remaining choices and evidence. An example in a design document is not executable setup guidance until the corresponding implementation and user documentation exist.

