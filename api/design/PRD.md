# Melodee product requirements

This document specifies the outcomes required by the greenfield redesign. Requirement identifiers are stable references for implementation and acceptance. **Core** includes both foundational capabilities and the features required before the user's personal production cutover. Sequencing a Core feature later does not move it into backlog.

The authoritative domain terms are defined in [GLOSSARY](GLOSSARY.md), accepted choices in [DECISIONS](DECISIONS.md), and engineering details in [SPEC](SPEC.md). Numeric performance budgets are established by the validation process rather than presented as measurements that do not yet exist.

## Product purpose and users

Melodee provides a coherent personal Catalog in which listeners find and play Tracks without managing source editions or duplicates. Administrators manage media, reconciliation, metadata, storage, accounts, and operations. Editors receive explicitly granted Catalog-editing capabilities. The CLI exposes authorized listener and administrative workflows through the same API.

The initial production qualification reflects an existing collection of approximately 550,000–600,000 Tracks and four users, as reported by the owner. The project remains FOSS and supports independently operated instances. There is no assumption that every instance uses the same providers, authentication methods, storage paths, or clients. Optional integrations must fail independently.

## Catalog and identity

| ID | Required outcome |
|---|---|
| CAT-01 | Use Artist, Release, and Track consistently across all native product surfaces and contracts |
| CAT-02 | Give each accepted real Artist identity a stable canonical identity; store aliases and structured credits without treating equal normalized names as a universal identity key |
| CAT-03 | Parse featuring/joint billing into credits where evidence supports it, while preserving real ensemble names and ambiguous input for review |
| CAT-04 | Represent an accepted distinct Track once, independently of its Release memberships, playlist occurrences, source observations, and preferred media |
| CAT-05 | Reconcile reissues into the underlying canonical Release, preserving its chosen original title/date/order while incorporating accepted media upgrades and eligible new studio Tracks |
| CAT-06 | Preserve Virtual Releases as titled, ordered entities referencing canonical Tracks, including exclusive Tracks and Tracks whose original Release is absent |
| CAT-07 | Require exactly one main Release Artist for each published Release; use the reserved Various Artists identity only for confirmed multi-Artist Releases |
| CAT-08 | Preserve distinct live, remix, cover, alternate, and classical interpretation identities when materially different; do not merge by title or composition alone |
| CAT-09 | Merge and split through audited reconciliation that preserves references and user state and explicitly identifies historical attribution that cannot be recovered automatically |
| CAT-10 | Preserve manual corrections, preferred-asset selections, negative matches, and field locks against automatic enrichment |
| CAT-11 | Keep source provenance sufficient to explain accepted decisions, bounded by purpose and retention rather than duplicating every provider response indefinitely |

## Search, MQL, and personal state

| ID | Required outcome |
|---|---|
| QRY-01 | Provide effective Artist, Release, and Track search in both native API and administrative workflows |
| QRY-02 | Artist search returns unique canonical Tracks involving accepted primary, joint, and featured participation; additional role defaults are specified before release |
| QRY-03 | Preserve quotes, Unicode, punctuation, and original display text through storage, JSON, URLs, search, UI rendering, and CLI export |
| QRY-04 | Provide a typed, versioned MQL parser/validator and bounded server execution using safe query construction and authorization constraints |
| QRY-05 | Every Dynamic Playlist stores a validated MQL definition; personalized evaluation uses the authorized requesting user |
| QRY-06 | Random/dynamic result traversal avoids accidental duplicate weighting from Release or credit joins and defines stable pagination/session behavior |
| QRY-07 | Use a fixed, version-controlled genre vocabulary derived from ID3 conventions, including an explicit Christmas category and modest safe aliases |
| QRY-08 | Allow users to exclude genres from automatic/random playback without hiding explicit search or blocking an explicit play request |
| USR-01 | Store favorites/likes once per user and canonical entity, displaying consistent Track state on every Release and client |
| USR-02 | Keep personal ratings, dislikes, pins, preferences, bookmarks, and history associated with the appropriate canonical identity and authorized user; preserve imported fields even where a UI is deferred |
| USR-03 | Preferred-media replacement and accepted reconciliation preserve favorites, playlist references, and listening history |
| USR-04 | Support repeatable user-state import/export through API and CLI, with previews, mapping provenance, conflicts, partial recovery, and unresolved entries |
| USR-05 | Reconcile cumulative counts and individual listening events without double-counting; reimporting a snapshot or retrying an event does not inflate statistics |

## Playlists

| ID | Required outcome |
|---|---|
| PLY-01 | Static playlists preserve entry identity, ordering, and intentional repeated Tracks |
| PLY-02 | Import and export static playlists through the CLI/API, with explicit create/append/replace intent and idempotent submission |
| PLY-03 | Support concert set-list workflows with multiple acts, sections, covers, and optional concert metadata |
| PLY-04 | Resolve the requested performing Artist and Track deliberately; report absent or ambiguous covers rather than substituting another Artist or live Track silently |
| PLY-05 | Export Dynamic Playlist definitions separately from evaluated snapshots; cross-instance imports resolve namespaced IDs with fallback evidence |
| PLY-06 | Preserve playlist visibility and authorization; sharing a query definition does not share its creator's private personal state |

## Inbound and metadata

| ID | Required outcome |
|---|---|
| ING-01 | Detect ready inputs from configured physical inbound points without importing partially written files |
| ING-02 | Prevent duplicate Artist, Release, and Track creation across batches, concurrent workers, retries, and multiple storage points |
| ING-03 | Resolve identity before unnecessary normalization and publication; distinguish byte duplicates, equivalent Tracks, useful memberships, and genuine new content |
| ING-04 | Produce explainable outcomes with stable reason codes, relevant evidence, processing stage, timings, correlation, and an actionable review path |
| ING-05 | Publish accepted playable content through one recoverable workflow; do not require a later periodic Catalog insertion job |
| ING-06 | Preserve unique and ambiguous content until its disposition is verified. Source cleanup occurs only under an explicit policy after safe publication or verified duplicate retention |
| ING-07 | Make retries produce idempotent Catalog, membership, media, and event effects; interrupted work resumes or reconciles safely |
| ING-08 | Respect per-provider rate limits, concurrency, cache rules, attribution/usage terms, and outages; optional enrichment does not unnecessarily block playable publication |
| ING-09 | Support the configured local MusicBrainz-derived decentdb source and independent online metadata/artwork adapters without coupling Catalog identity to provider availability |
| ING-10 | Permit optional AI-assisted reconciliation using bounded structured evidence, validated candidate IDs, privacy controls, and deterministic/manual authority |

## Storage, audio, and delivery

| ID | Required outcome |
|---|---|
| STO-01 | Store no binary objects in any Melodee database, including encoded or compressed object payloads disguised as text/JSON |
| STO-02 | Support multiple physical Storage Volumes in one Catalog, including mounted NAS/NFS paths, without a logical Library access partition model |
| STO-03 | Validate volume identity/health before writes; a missing mount cannot become an unnoticed local fallback directory or imply Catalog deletion |
| STO-04 | Publish, move, replace, and collect media through recoverable procedures that preserve references and in-flight playback |
| STO-05 | Manage authoritative objects, derived caches, and temporary/pending objects with explicit ownership, retention, quotas, and recovery semantics |
| STO-06 | Deliver large cover grids through precomputed/versioned image variants and bounded caching, qualified under concurrent playback and ingestion |
| AUD-01 | Default non-MP3 normalization to libmp3lame MP3, 320 kbps CBR, 48 kHz; preserve existing MP3 without re-encoding |
| AUD-02 | Native clients receive preferred stored audio at its stored quality, with direct streaming/range behavior and bounded temporary prefetch |
| AUD-03 | Honor supported compatibility transcoding requests using derived assets; never replace preferred audio with a bandwidth derivative |
| AUD-04 | Separate fetched bytes from listening events; temporary caches and prefetch do not create false plays |
| AUD-05 | Select accepted media upgrades using evidence and policy, not simply newer date, larger file, or higher nominal bitrate |

## Applications and authentication

| ID | Required outcome |
|---|---|
| APP-01 | Keep the Rust/PostgreSQL API headless and independently buildable/deployable from web applications |
| APP-02 | Build the admin portal with React, TypeScript, Vite, Mantine, and React Router v7, for administrators and editors |
| APP-03 | Provide a separate auth/account UI usable without deploying or granting access to the admin portal |
| APP-04 | Retain the Kotlin Android and React/Electron Meloamp applications, adapting their contracts and authentication |
| APP-05 | Provide a general-use CLI using the public API, with appropriate machine-readable output, exit behavior, and authorized administration |
| APP-06 | Define versioned OpenAPI contracts, stable public references, meaningful errors, pagination, optimistic concurrency, and retry/idempotency behavior |
| AUT-01 | Implement narrow native authentication in the `melodee-auth` crate using mature cryptographic/protocol libraries |
| AUT-02 | Support Google OIDC, passkeys, magic links, account recovery, linked identities, and revocable device sessions, with deployment-configurable providers |
| AUT-03 | Preserve a stable Melodee user across login methods and reject unsafe silent account linking based solely on an email match |
| AUT-04 | Use protected browser sessions and appropriate native/CLI authorization flows, without treating a native app as capable of keeping a confidential client secret |
| AUT-05 | Support Android biometric convenience without obstructing authorized background playback and Android Auto |
| AUT-06 | Enforce authorization in the API for listener, editor, admin, automation, and public-share capabilities; UI visibility is not enforcement |
| AUT-07 | Provide explicit revocation, scoped credentials, recovery/first-admin procedures, abuse controls, and secret-safe logging/configuration |
| AUT-08 | Prove the supported OpenSubsonic/Jellyfin authentication matrix early; do not claim passwordless native flows automatically satisfy third-party clients |

## Playback ecosystem and cutover features

| ID | Required outcome |
|---|---|
| ECO-01 | Support OpenSubsonic through documented adapters and an executable compatibility matrix against selected real clients |
| ECO-02 | Support Jellyfin compatibility through a documented subset and real-client qualification rather than claiming full server parity |
| ECO-03 | Provide native scrobbling, user listening statistics, and charts derived from reconciled canonical listening events/state |
| ECO-04 | Provide revocable public sharing with narrowly scoped access and a defined browser/client experience independent of the headless API |
| ECO-05 | Keep canonical favorites/history coherent through any compatibility-only occurrence identifiers or external naming conventions |

## Jobs, operations, and engineering quality

| ID | Required outcome |
|---|---|
| OPS-01 | Persist background work and schedules, recover safely after interruption, and expose attempts, progress, failures, retries, and safe cancellation |
| OPS-02 | Administrators configure concurrency for every job type through API/Admin/CLI; effective limits account for global/resource/provider constraints |
| OPS-03 | Define runtime limit changes, pause/drain, timeouts, retry policy, schedule overlap, and lease ownership so multiple workers cannot bypass limits or commit stale effects |
| OPS-04 | Provide in-app, SMTP, and Telegram notifications with subscriptions, authorization, aggregation, dedupe, rate controls, delivery status, and retries |
| OPS-05 | Use structured/human-readable logs outside PostgreSQL; keep compact audit/job/event metadata with explicit retention |
| OPS-06 | Deliver typed configuration, environment/file secret handling, health/readiness, metrics, and sanitized diagnostics |
| OPS-07 | Support container-first deployment, explicit mounts, least-privilege service execution, and documented operational dependencies |
| OPS-08 | Back up and restore PostgreSQL, authoritative media, configuration/keys, and pending sole-copy work with a consistent recovery procedure |
| OPS-09 | Upgrade through versioned migrations, preflight checks, documented compatibility, and rehearsed recovery; do not assume binary rollback reverses a schema change |
| OPS-10 | Bound caches, queues, histories, observations, audit detail, and retained failures so routine operation does not create uncontrolled storage growth |
| ENG-01 | Maintain a normalized schema, justify derived data/indexes, and measure database footprint with a repeatable method |
| ENG-02 | Keep ordinary unit tests fast and deterministic; separate integration, security, contract, media, scale, and soak suites |
| ENG-03 | Measure ingestion-to-playable latency, queue delay, duplicate efficiency, search, cover delivery, playback contention, and recovery using a declared reference environment |
| ENG-04 | Preserve the C# database/export and existing collection during read-only discovery and staged migration; historical cleanup is a separate explicitly authorized operation |
| ENG-05 | Maintain dependency/license review, provenance, an operational feature matrix, and backward-compatible data/export evolution without mandatory usage telemetry |

## Quality and mandatory admission

| ID | Requirement |
|---|---|
| MQS-01 | Provide MQS as a foundational deterministic assessment with separate mandatory validation, metadata quality, audio quality and independent CMA identity confidence. |
| MQS-02 | Require nonempty readable valid supported audio and positive finite duration; verify applicable structure/decoding and final output before publication. |
| MQS-03 | Require Track title and Release title, nonblank and 1–1,000 Unicode characters; preserve display punctuation and separate normalized forms. |
| MQS-04 | Require a valid Track number 1–5,000 in each published Release Membership, not on canonical Track identity; support disc context and legitimate repeats. |
| MQS-05 | Require a known plausible nonzero Release published year, exactly one main Release Artist and resolved Track Artist Credits; do not invent missing facts or use Various Artists as unknown. |
| MQS-06 | Resolve required metadata using bounded file/path/tag/NFO/CUE/SFV/M3U evidence, verified Catalog knowledge and approved providers; hold unresolved inputs safely. |
| MQS-07 | Represent validated independent facts, source classes and concerns in separate versioned compact masks with unique bit positions; never compare mask magnitude as quality. |
| MQS-08 | Calculate scores with versioned deterministic typed policy, bounded components and explicit unknown/stale status; never use score alone to determine identity or delete files. |
| MQS-09 | Use field-specific metadata authority, applicable validated Catalog decisions and editorial locks; do not award points for merely consulting providers or count dependent evidence twice. |
| MQS-10 | Retain compact source encoding/provenance and actual output facts; compare audio using validated evidence and never assume higher nominal bitrate/sample rate proves quality. |
| MQS-11 | For equivalent Tracks independently reconcile metadata, memberships and preferred Media Asset; preserve user state, retain incumbent on tie/insufficient evidence and verify output before switch. |
| MQS-12 | Expose current assessment status, reasons, policy version and quality/technical fields through authorized API, MQL, CLI and Admin Quality Explorer. |
| MQS-13 | Support bounded version-aware reassessment and significant change history without needless re-encoding, repeated expensive inspections or silent score comparability across versions. |
| MQS-14 | Preserve or derive the legacy C# Track information inventory in appropriate normalized scopes for future reporting/discovery; optional/deferred fields do not block publication. |

## Statistics and reporting

| ID | Requirement |
|---|---|
| STAT-01 | Every applicable subsystem defines and captures necessary reportable facts, identity, scope, units, timing and coverage at the source from the first implementation slice. |
| STAT-02 | Catalog reports count canonical Artists, Releases, Tracks, memberships and Media Assets at their defined grain, with growth/acquisition and completeness history. |
| STAT-03 | Capture ingestion distinct-item outcomes, attempt/effect distinctions, stage timing, readiness/queue/review delay and actual time to playable/searchable. |
| STAT-04 | Report CMA reuse, duplicate prevention, structured credit resolution, reissue/Virtual Release effects and verified improvements, with defined denominators and overlapping dimensions. |
| STAT-05 | Report MQS component/overall distributions and quality changes with comparable policy versions, scope, unknown/stale coverage and AIR decision outcomes. |
| STAT-06 | Use accepted native/protocol scrobbles and reconciled imported facts for canonical listening history, charts, duration and listening statistics. |
| STAT-07 | Never count prefetch, artwork requests or streamed bytes as proof of listening; preserve independent repeated plays and deduplicate replayed submissions. |
| STAT-08 | Report unique asset/storage bytes, per-volume utilization, derived cache and verified reclaimed bytes separately from estimated avoided storage. |
| STAT-09 | Preserve compact historical snapshots/buckets and report definition versions, windows, freshness, source coverage and late/corrected data without fabricating history. |
| STAT-10 | Separate durable business facts, bounded aggregate history, operational metrics and external diagnostic logs; no permanent DB row per request or progress tick. |
| STAT-11 | Expose report data through authorized native API and general-use CLI with filters, stable units, defined grouping and bounded results. |
| STAT-12 | Provide comprehensive Admin statistics/reporting navigation, date ranges, sorting, drill-down and actionable review details; personal reports available to authorized consumer clients. |
| STAT-13 | Support authorized CSV/JSON export with bounded memory, limits, coverage and safe serialization. |
| STAT-14 | Apply explicit retention/consolidation and recovery rules; preserve needed idempotency, correction, user and sole-copy facts, distinguish recomputable and finalized history. |
| STAT-15 | Enforce privacy and role/user scope for reports, export, aggregates, charts, MQL and metric labels; missing/unknown data is not silently zero. |
| STAT-16 | No mandatory external usage telemetry or mandatory external analytics infrastructure. |
| STAT-17 | Measure reporting capture/storage/query overhead and aggregation lag at representative scale with active playback, covers and ingestion; enforce resource and query bounds. |

## Backlog boundary

Webhooks, Last.fm integration, additional notification transports, lyrics, advanced recommendations, specialized podcast/audiobook workflows, broad plugin/script platforms, jukebox/party features, and other unselected legacy extras are backlog. Non-musical Tracks are valid in the core model regardless of whether specialized application features are built.

Provider breadth beyond the selected initial adapters is extensible backlog. An optional AI adapter can be available without becoming required infrastructure. Permanent offline-download management is outside the accepted native playback scope; bounded temporary playback caching is included.

No project license, universal third-party client support claim, exact Rust crate version, final MQL grammar, fixed API major version number, or guaranteed benchmark figure is established by this document. Those choices follow the [validation register](VALIDATION.md) where applicable.

## Success and release readiness

A successful release demonstrates a coherent canonical Catalog, no regressions in accepted identity/state behavior, reliable and observable ingestion, usable retained clients, the committed cutover feature set, and rehearsed operations at realistic scale. A green unit-test suite or a small demo Catalog alone is insufficient.

Every requirement is mapped to acceptance scenarios in [ACCEPTANCE](ACCEPTANCE.md). The implementation plan identifies the first slice in which a requirement is exercised and the later production gate in which it is qualified at scale.

