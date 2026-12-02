# Melodee implementation sequence

Build the redesign in observable end-to-end slices. The existing Rust test Catalog does not need schema compatibility; the historical C# database, export, and collection remain source material. Reuse code only after evaluating whether its behavior and dependencies fit the new contracts.

This is a dependency plan, not a delivery-date estimate. Each slice has a concrete exit gate. Exact work duration depends on repository assessment, chosen libraries, required compatibility clients, and measured scale. No application implementation or production reset is performed by this design package.

For current execution state and the resumable cursor, see [implementation status](IMPLEMENTATION-STATUS.md) and [the execution guide](EXECUTION-GUIDE.md). This document remains the stage/exit authority; the guide and ledger are process companions.

Acceptance references identify the behavior exercised in each slice. A scenario spanning later features is only partially exercised until those features exist; the exit text states the required scope at that stage. Complete production coverage of all Core requirements remains the S6 gate.

## S0 — Establish the foundation and prove high-risk boundaries

Create the new source layout and separate application build/deployment boundaries when implementation begins. Adopt this baseline, pin toolchains/dependencies after review, establish a fast default unit-test command, and provide separate suites for integration, contracts, media/security, and load/soak. Select only the small number of crates/modules necessary to make ownership explicit.

Prepare a synthetic/reference corpus for reissues, remasters, Virtual Releases with exclusives, same-name Artists, featured credits, actual ensemble names, classical interpretations, live/remix distinctions, non-musical Tracks, malformed files, quoted/non-Latin titles, and repeated playlists. Keep private legacy exports out of the repository.

Define the MQS mandatory-fact registry, typed result and calibration plan (V22–V23); define reporting grain and durable effect/capture contracts (V25). Use [START-HERE](START-HERE.md) as the first work-packet sequence. Do not lock numeric score weights or reporting budgets without evidence.

Run bounded spikes for native authentication and required compatibility-client login; protected auth-file persistence; identity IDs/redirects; file publication on local/NFS mounts; and the initial schema footprint/search assumptions. These spikes resolve the highest-cost structural risks before building a large UI or full importer.

**Exit:** accepted constraints encoded in review guidance and meaningful checks; first ID/relational/API contracts; initial threat model and client matrix; no hidden reliance on binary database storage; documented open gate owners; working fast test feedback. V01–V07, V11, V16, V20, V22–V23 and V25 have enough evidence to support the next slice, with explicitly bounded remaining work.

## S1 — One safe canonical path from input to playback

Implement Artist/Track/Release identities, credits, memberships, preferred assets, and minimum user favorite state. Implement one registered volume, durable file publication and recovery, readiness detection, byte/evidence inspection, coordinated identity resolution, and direct authenticated playback. Add durable job execution with deliberately constrained worker ownership until cross-process concurrency is proved.

Implement MQS required admission and initial approved quality rubric with current assessment revisions, independent metadata/audio reconciliation and verified output. Capture durable reportable source-generation outcomes and timestamps in the same commit as Catalog effects, plus initial snapshot/metrics semantics. Establish native listening event identity contract before real client reporting. Do not run real 40K ingestion without instrumentation. V24/V26 initial schema and V25 capture are S1 dependencies.

Expose the first native contracts and a thin CLI/admin development surface for
inspection. Use the validated authentication mechanics from S0-06 (digest-only
sessions, rotation/replay detection, one-time challenges, PKCE); S3 extends and
qualifies them, it does not gate the first contract. Test-only fixtures must not
become a production bypass, and unqualified authentication must not be exposed
publicly. New accepted content becomes searchable and playable without a second periodic insertion cycle.

Demonstrate the flagship scenario: a base Release, an equivalent later source with an upgrade, three eligible new Tracks, and a Virtual Release referencing existing plus exclusive Tracks. Favorite a Track before the upgrade and verify the same favorite in every location afterward. Run duplicate concurrent input and interrupted-publication cases.

**Exit:** complete small collection flows through CMA, safe storage and playback; no duplicate entities from supported concurrent/retry execution; no database binary objects; old IDs/state survive supported changes; critical crash windows recover. Primary acceptance coverage: A01, A04–A06, A11–A12, A24, A26–A27, A30, A33, A40–A42, A55–A63 and A66–A69 within the initial supported worker and API scope.

## S2 — Reliable ingestion, reconciliation, and administration

Expand multiple inbound and Storage Volumes, including verified NAS/NFS behavior; review/quarantine; preferred-asset policy; credit resolution; manual field locks; correction provenance; safe source cleanup policy; and provider enrichment. Bring in the local MusicBrainz-derived decentdb adapter with versioned snapshot replacement, then selected online/artwork adapters with rate/cache/license controls. Optional AI comes after deterministic resolution and review are useful.

Complete operational job controls for every type, atomic resource admission, global/per-volume/provider bounds, pause/drain/retry/cancel, progress, reason codes, and notification groundwork. Build the admin/editor workflows around actual search, review, and operations rather than a consumer player layout.

Expand calibrated MQS reassessment, selected field provenance and legacy field inventory. Deliver initial quality/ingestion/CMA/storage/provider reports through API/CLI/Admin, with effect replay, snapshots and bounded rollups. Close V22–V24 and applicable V25–V27 gates before accepting unattended upgrades and representative import.

Measure duplicate-heavy and new-content batches separately. Add cover variants, bounded caches, and failure isolation. Establish baseline schema/ingestion/cover metrics before tuning or adding search infrastructure.

**Exit:** a representative 40,000-Track ingestion and reconciliation rehearsal succeeds; outcomes are explainable; concurrency controls work under competing claims and degraded mounts; corrections remain stable; provider outages do not block otherwise resolvable content; admin search is functional. Primary acceptance coverage: A02–A14, A24–A33 and A40–A43 for implemented capabilities. Include A64–A70, A73–A76 and the 40,000-Track portions of A79 as applicable. Begin the 40,000-Track portion of A50; full 600,000-Track qualification remains S6, and complete compatibility transcoding/notification delivery remains in S5.

## S3 — Production authentication and retained clients

Finish `melodee-auth` and the separate auth UI: provider links, passkeys, magic links, stable accounts, device sessions, recovery, revocation, scoped automation access, and secret-safe storage. Prove challenge/revocation races and refresh-response-loss behavior. Close the compatibility authentication mechanism choice against selected actual clients.

Adapt Android and Meloamp using the new native API. Preserve playback reliability, background behavior, Android Auto, temporary prefetch, and full-quality preferred audio. Add typed generated contracts only after the generator/client build is validated. Refactor incrementally rather than replacing application shells and playback stacks.

**Exit:** real-device end-to-end login, recovery, device revocation, playback, favorites, and background refresh pass; authentication works without the admin portal; no unsupported claims about Electron secret backends or Android biometric behavior; compatibility credential mechanism proven. Key acceptance: A35–A39, A45–A46.

S3 can proceed in parallel with S2 after S0 contracts stabilize. Its security gates remain mandatory before exposing a production instance.

## S4 — MQL, playlists, and historical listener state

Implement the typed MQL grammar/registry, validation/explanation, authorized current-user and aggregate fields, bounded execution, and stable dynamic/random sessions. Implement static entry IDs, intentional repeats, concert metadata/sections, import previews, and explicit create/append/replace operations. Preserve JSON/Unicode/URL correctness across clients and CLI.

Build permanent user-state import/export. Establish account mapping, source namespaces, manifest validation, idempotent receipts, pending resolution, favorite/rating conflicts, cumulative-count/event reconciliation, and resume after interruption. Validate with synthetic fixtures and the supplied export under a protected local workflow.

Implement native listening events, canonical statistics and charts using the capture contracts established in S0/S1. Expand MQL quality fields and personal report/export authorization; reconcile late and undated imports and policy-versioned quality histories. Define qualifying-play and credit-attribution policy before releasing charts. Apply genre exclusions to automatic playback; preserve explicit play behavior.

**Exit:** current-user queries are private and correct; concert import preserves intended Artists/order/repeats; repeated state imports do not multiply favorites or plays; no historical count inflation; missing references remain visible and resolve later. Primary acceptance coverage: A13–A23, A43 and native-event portions of A48, A64, A71–A72 and A76–A77. Full adapter-alias behavior, protocol event reporting and public sharing are S5 gates.

## S5 — Compatibility, sharing, and operational completeness

Complete OpenSubsonic and Jellyfin adapters against the supported client/version matrix: authentication, search/browse, playback/range/transcoding, cover art, favorites, playlists, and listening events as applicable. Demonstrate any membership alias contract without creating duplicate Track state or weighting. Publish supported capabilities accurately.

Build public sharing with the chosen separate frontend ownership and explicit snapshot/live membership behavior. Verify expiry/revocation, narrow scope, private metadata exclusion, and cache behavior. Deliver in-app, SMTP, and Telegram notification configuration and diagnostics. Webhooks stay backlog.

Complete installation/configuration documentation, secret handling, doctor, health/metrics, backup/restore, upgrades, migrations, dependency/license records, and sanitized support bundles. Restore onto a clean environment, including protected authentication objects, pending sole-copy work, reporting facts and non-rebuildable retained summaries. Verify retention/consolidation, metrics privacy and report recovery (A75–A78).

**Exit:** committed production features work with real clients; public shares are bounded and revocable; Telegram is delivered through the configured system in an authorized test; recovery preserves Catalog and personal state; documentation matches implemented behavior. Key acceptance: A35–A49, A51–A54.

## S6 — Scale rehearsal and production cutover

Run isolated load/soak and failure suites on representative approximately 600,000-Track scale, including credits, memberships, personal state and duplicate-heavy inbound. Measure concurrency effects on playback, searches and large cover grids, database growth/retention, NAS interruptions, provider throttling, and restart/restore. Review unresolved identity decisions and false merges, not only throughput. Qualify MQS comparison/calibration and reporting overhead, storage growth, lag, privacy and concurrent query/export under load; A79 and V27 are production gates.

Ingest the historical collection read-only from the old storage, applying the verified capacity plan. Reconcile listener state in batches, then execute the chosen final-delta/write-freeze procedure. Qualify the four-user personal use cases and selected external clients. Keep a checkpoint and a documented recovery path for new writes after switching.

**Exit:** all cutover Core requirements are covered by passed acceptance evidence; no unresolved release-blocking gate; source integrity and state reconciliation reports reviewed; restore/upgrade rehearsals passed; clients and public sharing verified; operators understand supported limits. Historical duplicate cleanup remains a separate later task.

## Implementation work-packet discipline

Each work packet states the problem, the affected requirement IDs, the contract/invariant, implementation scope, meaningful verification, and any unresolved gate. Include reportable facts, their grain, timing, logical effect identity, authorization and retention for applicable work; capture is a completion criterion, not a later task. A pull request should explain resulting behavior and evidence, not simply enumerate files.

Do not require every packet to rerun scale tests. Use fast local tests for pure logic, targeted integration for transactional/storage/auth risks, client-contract tests for adapters, and scheduled/release-scale testing for resource behavior. Once the needed verification passes, continue delivery.

## Cutover completion checklist

The release candidate must include canonical identities and Virtual Releases; duplicate-safe inbound; validated MQS and independent quality reconciliation; source-captured statistics/reporting and bounded aggregates; multiple physical volumes; media/artwork performance; authentication and retained clients; MQL/static/dynamic/concert playlists; preserved/importable listener state; charts/statistics/native scrobbling; public sharing; OpenSubsonic/Jellyfin; in-app/SMTP/Telegram; administrative job controls; and rehearsed deployment/backup/restore/upgrade.

A deferred item is documented in backlog with its user impact. It cannot be relabelled as deferred merely because its implementation was later in this plan. Conversely, the project need not reimplement every unused legacy feature to qualify this scope.

