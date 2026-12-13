# Accepted decisions and change control

> **Canonical authority.** The architectural decisions for this repository are the
> records in the single flat [`design/ADR/`](../../design/ADR/README.md) directory.
> This register is a supporting index of the API design conversation; it does not
> issue competing decisions. Where an entry here and a canonical ADR differ, the
> canonical ADR prevails, and a changed decision must be recorded through the ADR
> workflow in the root [`AGENTS.md`](../../AGENTS.md). The Proposed Dynamic
> Playlist entries below are not accepted decisions.

These decisions record the user's expressed choices and approved direction from the design conversation. Technical mechanics are specified in [SPEC](SPEC.md) and the architecture documents. Open implementation choices appear in [VALIDATION](VALIDATION.md). Historical attachments provide evidence; they do not reinstate superseded C# or Rust behavior.

## Decision register

> **Identifier note.** The historical register used the labels D33 and D34 twice. The MQS/catalog-provider rows are renumbered D39 and D40 here without changing their content; the session-lifetime D33 is reconciled to the accepted [ADR-0017](../../design/ADR/0017-session-refresh.md). The canonical architectural authority remains the ADR repository.

| ID | Accepted decision | Consequence |
|---|---|---|
| D01 | Begin a greenfield CMA redesign; the existing Rust test Catalog is expendable | Reuse useful components selectively. Preserve the C# historical source and media until a controlled migration is authorized |
| D02 | Use Artist, Release, and Track consistently | Apply the vocabulary in domain code, API, UI, CLI, logs, tests, and docs. Translate external protocol terms only at boundaries |
| D03 | Canonical identity is separate from source media and placement | Favorites, history, and references attach to canonical entities; files and memberships may change independently |
| D04 | Present one canonical Release for an underlying original Release | Accepted remasters and eligible studio delta Tracks can contribute to it; commercial editions do not produce a listener-facing edition tree |
| D05 | Virtual Releases preserve compilations and exclusive content through references | Shared Tracks reuse audio and listener state; genuinely new Tracks remain available even without another Release |
| D06 | Parse Artist billing into structured credits | Featuring, joint participation, aliases, and actual ensembles are modeled without creating composite Artists from tag strings |
| D07 | Search for an Artist includes accepted primary and featured participation | Canonical Tracks return once; a feature does not imply ownership of an entire Release |
| D08 | Every published Release has exactly one main Release Artist | The reserved Various Artists system identity covers confirmed multi-Artist Releases. Soundtrack, Theater, Original Cast, and Classical are classifications |
| D09 | Deliberate live and materially distinct remix/alternate Tracks can be separate | Preserve their identities and distinguish their presentation, including explicit LIVE labelling where applicable |
| D10 | `melodee-api` is Rust/PostgreSQL and headless | Admin and auth web assets are separate applications. Internal modules form a cohesive service rather than mandatory microservices |
| D11 | Admin UI uses React, Vite, Mantine, and React Router v7 | Its audience is administrators and editors. It requires effective Artist/Release/Track search and operational tools |
| D12 | Retain and refactor the Android and Meloamp clients | API contract changes are allowed; replacing these working clients wholesale is outside the plan |
| D13 | `melodee-cli` is a general-use API client | Support listener and administrative capabilities, including playlists and user-state import/export; no direct Catalog-database shortcut |
| D14 | Build narrowly scoped native authentication in `melodee-auth` with a separate auth UI | Support Google, passkeys, magic links, device sessions, and recovery using established libraries. Keep account identity independent of login methods |
| D15 | No binary objects in any Melodee database, with no exceptions | Filesystem-managed objects only; metadata and references in PostgreSQL; no encoded-payload workaround |
| D16 | One Catalog spans multiple physical Storage Volumes | NAS/NFS/local paths are storage and capacity concerns. Do not create a logical Library access model |
| D17 | Normalize accepted non-MP3 audio to MP3 320 kbps CBR at 48 kHz; preserve existing MP3 | Native playback uses preferred stored audio; requested compatibility derivatives remain separate and bounded |
| D18 | Duplicate prevention, speed, and useful logs are inbound priorities | Resolve before publication and unnecessary conversion; retain accepted new content; ambiguous cases have an actionable review path |
| D19 | Metadata providers are optional, bounded enrichment dependencies | Use the user's local MusicBrainz-derived decentdb source where configured; support independent online adapters and artwork expansion |
| D20 | AI may advise uncertain reconciliation | Local or remote inference is optional; deterministic policy and human controls retain authority; no destructive model-only decisions |
| D21 | MQL underpins every Dynamic Playlist | Server-owned typed validation, authorization, bounded execution, and portable definitions |
| D22 | Playlists and historical listener state are portable through API and CLI | Preserve concert order/repeats, liked Tracks, ratings, history, and unresolved mappings without duplicate imports |
| D23 | Genres remain deliberately simple | Fixed ID3-derived vocabulary with a Christmas category, modest aliases, and per-user automatic-playback exclusions |
| D24 | Charts, listening statistics, native scrobbling, public sharing, OpenSubsonic, and Jellyfin are required for personal production cutover | They are sequenced after foundations but cannot disappear into an indefinite backlog |
| D25 | Durable embedded background jobs and operational visibility are Core | Persist work, support recovery, separate transient progress from durable business effects, and bound retention |
| D26 | Administrators configure concurrency for every job type | Effective concurrency also respects global and resource limits; runtime changes have documented drain/pause semantics |
| D27 | Telegram is Core; Webhooks are backlog | In-app and SMTP notifications remain Core. Delivery is configurable, observable, deduplicated, and bounded |
| D28 | Container-first operation includes configuration, logging, monitoring, backups, recovery, and upgrades | Restore exercises and migration safety are release requirements, not post-release polish |
| D29 | Everyday unit testing must be fast | Heavy integration, media, scale, and soak tests are separate. The old 45-minute development feedback loop is unacceptable |
| D30 | Normalize the Catalog and measure performance rather than copying the existing Rust storage model | Keep evidence and operational history purposeful and bounded; prove database footprint, ingestion latency, and cover delivery at scale |
| D31 | MQS is a foundational capability with mandatory admission validation, separate metadata/audio assessments and independent CMA identity confidence | Required facts must be resolved before accepted publication; incomplete/ambiguous sources enter resolution/review rather than invented placeholders. A high score cannot bypass validation. |
| D32 | Use independent, versioned integer evidence masks and deterministic quality scoring | Masks represent facts, not numerical priority; actual weights and improvement thresholds require calibration. Identity and deletion authority never come from MQS alone. |
| D33 | One interactive session lifetime policy: 15-minute access window and 90-day absolute refresh family with independent authentication freshness | The accepted policy is [ADR-0017](../../design/ADR/0017-session-refresh.md): a 15-minute access window and a 90-day family absolute expiry. The earlier 30-day absolute figure in this register was superseded by that accepted decision; it is not current policy. Bootstrap, magic link, passkey, Google and recovery all issue the same lifetimes. Rotation or refresh never extends freshness; only a genuine authentication or verified step-up advances it. Device grants issue automation credentials (30 days), not interactive families. |
| D34 | Least-privilege automation delegation bounded by account authority | A credential's scopes are its ceiling, set when issued or when a device grant is approved. Administrative scopes (operations, reporting, catalog admin, providers) can only be delegated while the account holds the matching capability; effective authority is the intersection of scopes and current capabilities, so revocation applies immediately. Device approval is bound to the reviewed client and exact scope set. |
| D39 | Reconcile metadata, audio and memberships independently for equivalent Tracks | Preserve validated/locked metadata and stable Track identity; select preferred audio with verified lineage/quality evidence and avoid lossy re-encoding of existing MP3. Ties/uncertainty retain incumbent or review. |
| D40 | Melodee Catalog is a first-class metadata provider; MQS data is discoverable | Applicable validated local facts receive highest automated trust; manual locks win. Preserve compact source facts and the legacy C# field inventory in normalized ownership, expose quality through API/MQL/CLI/Admin. |
| D35 | Statistics and Reporting is designed into every applicable subsystem from inception | Capture meaningful committed outcomes and necessary time/identity/coverage facts before real ingestion and playback; reporting is not reconstructed from logs. |
| D36 | Separate canonical facts, historical aggregates, live metrics and external logs | Bounded retention, replay-safe aggregation, no per-request permanent telemetry, no database binary objects and no mandatory external collector. |
| D37 | Reporting is a first-class authorized ecosystem capability | Catalog growth, ingestion, CMA/MQS/AIR, listening/Charts, storage, provider and operational metrics through API, CLI and Admin; preserve privacy, define units/coverage, qualify overhead and protect playback. |
| D38 | Establish `melodee-api` `1.0.0` as the first official API and application release baseline; use Semantic Versioning for the API and `YYYY.M.PATCH` Calendar Versioning for the CLI, Auth UI, Admin UI, Android app and MeloAmp | API releases use `MAJOR.MINOR.PATCH`, preserve `/api/v1`, and reserve MAJOR for breaking contract changes. Applications version from their actual release month, declare API contract/capability compatibility separately, keep Android `versionCode` independent and monotonic, and preserve published upgrade identity. Development-era contract revisions through `1.8.0` remain historical engineering evidence, not supported public API versions. See [ADR-0016](../../design/ADR/0016-ecosystem-versioning.md). |

## Accepted Dynamic Playlist implementation decisions (2026-12-05)

The Dynamic Playlist decisions were accepted by the project owner on 2026-12-05
(owner instruction recorded in each record's `decision_reference`). The fixed
choices are in canonical ADRs
[ADR-0020](../../design/ADR/0020-dynamic-playlist-definitions-and-authority.md)
(definition/lifecycle/authority),
[ADR-0021](../../design/ADR/0021-bounded-dynamic-playlist-evaluations.md)
(evaluation sessions),
[ADR-0022](../../design/ADR/0022-community-rating-membership.md)
(community privacy), and
[ADR-0023](../../design/ADR/0023-dynamic-playlist-interchange.md)
(interchange), with the Admin UI scope in
[ADR-0005](../../design/ADR/0005-dynamic-playlist-management.md). The
[phase plan](../../design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md)
records implementation dependencies and tests. Implementation is additive and
does not publish a release, migrate private data or qualify production.

## Current catalog and operations decision records (2026-12-12)

These canonical ADRs govern the current API candidate. The project owner approved
all ADRs on 2026-12-12; ADR-0071–ADR-0073 are **Accepted**.

| Record | Status | Decision |
|---|---|---|
| [ADR-0071](../../design/ADR/0071-native-playback-presence.md) | Accepted | Authenticated native stream activity refreshes bounded Now Playing presence without a play; OpenSubsonic falsey `submission` and Jellyfin start/stop follow the same model; unknown-duration Tracks use the grace window |
| [ADR-0072](../../design/ADR/0072-review-queue-linked-track-deletion.md) | Accepted | Open review cases may be bulk-deleted; a linked committed Track is deleted through the ADR-0048 cascade and affected Releases report as incomplete (migration 0103) |
| [ADR-0073](../../design/ADR/0073-read-only-configuration-and-doctor.md) | Accepted | Configuration stays environment-only with a redacted read-only view; System Doctor runs bounded checks; administrators receive a default in-app warning subscription (migration 0102) |
| [ADR-0074](../../design/ADR/0074-artist-merge-with-release-mapping.md) | Accepted | Administrative Artist merge with explicit Release mapping, quality-aware Track consolidation, full state transfer and a one-way audited hard delete with no redirect (migration 0104) |

ADR-0069 (Track metadata editor and tag write-back, migration 0100) and ADR-0070
(existing-account invitation re-issue) are also Accepted and additive under
`/api/v1`. See the ADR status column; do not infer acceptance from implementation
or passing tests.

## Superseded or rejected alternatives

| Earlier possibility | Current position |
|---|---|
| A nullable main Release Artist for Various Artists Releases | Superseded by D08: exactly one required main Release Artist |
| Preserving all commercial editions and Release Groups as the primary listening model | Superseded by canonical Releases and source provenance |
| Throwing away compilation identity after harvesting Tracks | Superseded by Virtual Releases with explicit ordered memberships |
| Creating a special Theater Artist by copying C# substitution behavior | Historical reference only; use classifications and real credits |
| Preserving the existing Rust database/UI/API merely because they exist | Not required; the greenfield design is the baseline |
| Rebuilding Android or Meloamp from scratch | Outside the accepted scope |
| Storing audio, images, or any other binary objects in PostgreSQL | Categorically rejected; not an open optimization question |
| Treating Storage Volumes as listener access partitions | Rejected; physical storage points serve one Catalog |
| Calling the current conversion profile 320 VBR | Corrected to the explicit CBR profile in D17 |
| Putting Webhooks in Core | Superseded by the final notification decision: backlog |
| Making load testing part of ordinary unit-test execution | Rejected; independent suite and release qualification |
| Ranking a raw evidence mask as a score or treating a higher MQS as proof of duplicate identity | Rejected by D31–D32 and D39–D40; versioned scores and independent CMA evidence govern different decisions |
| Selecting one whole input as winner for both metadata and audio | Rejected; independently reconcile valid fields, memberships and preferred media |
| Adding statistics after collecting real content or logging every request in PostgreSQL | Rejected by D35–D37; source capture with bounded facts, summaries and separate metrics/logs |
| Treating examples of MQL JSON, IDs, commands, timers, or thresholds as final API contracts | Examples inform intent; exact contracts and measurable budgets are validated before implementation |

## Change process

For a changed accepted decision, record the request and rationale, identify affected requirement IDs, update the relevant specification and acceptance cases, and add a changelog entry. Preserve the historical decision with its superseding reference. Do not silently edit one implementation document into conflict with the rest of the baseline.

Implementation discoveries can change candidate tools, indexes, data types, and algorithms without requiring the product decisions to be reopened. Record the evidence in the relevant validation item. If no compliant implementation exists, present the concrete constraint and alternatives; do not invent an exception to a closed requirement.

This baseline defines intended behavior. It does not authorize immediate production deletion, external notification delivery, repository publication, or replacement of historical data. Those operational actions belong to their later execution tasks and cutover procedure.

