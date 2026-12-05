# Acceptance and verification criteria

These scenarios define observable success. They are a specification for future tests and release evidence, not a claim that application tests have already run. Each scenario references the [product requirements](PRD.md). One scenario can be demonstrated by several focused tests; avoid copying a large end-to-end setup into every unit test.

## Verification layers

| Layer | Purpose | Normal development use |
|---|---|---|
| Unit | Pure identity policies, parsing, state transitions, serializers and query validation | Fast default suite; deterministic and in-process |
| Integration | PostgreSQL constraints/transactions, storage publication, jobs, adapters and failure injection | Run targeted suites for affected risks; separate from unit command |
| Client/contract | Real API schema, browser/mobile/desktop behavior, compatibility applications | Targeted by interface change; complete suite before release |
| Media/security | Encoder/decoder fixtures, streaming behavior, credential flows and adversarial cases | Separate prerequisites for affected implementation and release |
| Operations | Deploy, restart, migrate, backup, restore and recover on supported environments | Rehearsal and release gate |
| Scale/soak | Representative 40,000/600,000-Track workload, contention, retention and endurance | Isolated scheduled/manual release qualification |

Evidence records the revision, fixture/dataset, environment, configuration, expected outcome, actual outcome, and unresolved limitation. Unit tests that duplicate a trivial implementation statement are not a substitute for meaningful transactional, protocol, and failure coverage.

## Canonical Catalog

| ID | Scenario and required result | Requirements | Primary layer |
|---|---|---|---|
| A01 | Inspect native contracts, labels, CLI help, logs, and domain code. Artist, Release, and Track are consistent, including non-musical content. External protocol/source terms occur only at documented boundaries. | CAT-01 | Contract/review |
| A02 | Import primary/featured billing and genuine ensemble names, including `Elton John ft. Dua Lipa`, `AC/DC`, and punctuation-rich group names. Resolve appropriate credits without fabricated composite Artists or blind delimiter splitting; preserve uncertain observations. | CAT-02, CAT-03, QRY-02 | Unit + integration |
| A03 | Present two evidenced same-name Artists and several aliases for one Artist. Keep real homonyms distinct and aliases correctly scoped. No universal unique normalized-name constraint forces a false merge. | CAT-02, ING-02 | Integration |
| A04 | Import a ten-Track original and a later source containing equivalent originals plus three eligible studio additions. Show one canonical Release, preserve selected original metadata/order and existing Track IDs, add delta memberships, and change preferred media only under the accepted policy. | CAT-04, CAT-05, AUD-05, USR-03 | Integration + client |
| A05 | Add a Virtual Release with fifteen already-owned Tracks and three exclusives; repeat with missing original Releases. Preserve its title/order/artwork and all exclusives, reuse canonical state/audio, and avoid another copy per membership. | CAT-04, CAT-06, USR-01 | Integration |
| A06 | Publish single-Artist, Various Artists, cast, soundtrack, and classical Releases. Each has exactly one main Release Artist. Confirmed collections can use Various Artists; unresolved attribution remains reviewable and does not silently become Various Artists. | CAT-07 | Integration |
| A07 | Compare live, remix, edit, cover, and classical-interpretation examples with similar titles/durations. Preserve materially distinct Tracks and explicit LIVE presentation. A common composition or title is insufficient for collapse. | CAT-08 | Unit + media |
| A08 | Compare byte-identical input, differently encoded equivalent audio, and fingerprint-similar distinct content. Demonstrate separate byte reuse, semantic identity, and membership decisions; uncertain evidence does not authorize destructive cleanup. | CAT-04, ING-03, AUD-05 | Media + integration |
| A09 | Merge accepted duplicates with favorites, ratings, playlists, history and aliases, then exercise supported reversal/split. No dangling IDs or duplicated state; deliberate repeats survive. Unrecoverable historical attribution is explicitly reviewed rather than guessed. | CAT-09, USR-02, USR-03 | Integration |
| A10 | Apply a manual title/credit/asset lock and negative match, then reimport and enrich. Preserve the correction, explain the rejected automatic change, and retain only purpose-bound decision evidence under the defined retention policy. | CAT-10, CAT-11, ING-04 | Integration |
| A11 | Concurrently import repeated observations in one batch and competing worker batches, then crash/retry at creation boundaries. Produce one entity for each accepted identity and correct memberships/events; retain real homonyms. | ING-02, ING-07, CAT-02 | Concurrency integration |
| A12 | Complete an accepted local import with optional providers offline. The Track becomes searchable and playable through the same publication workflow, with accurate pending-enrichment status; no later nightly Catalog insertion is required. | ING-05, APP-06 | Integration + client |

## Search, MQL, playlists, and personal state

| ID | Scenario and required result | Requirements | Primary layer |
|---|---|---|---|
| A13 | Search as listener and editor across Artist, Release and Track fields. Featured Artist queries include credited Tracks once and do not grant whole-Release attribution. Admin search returns actionable entities and respects permissions. | QRY-01, QRY-02, APP-02, AUT-06 | Client + integration |
| A14 | Round-trip a title containing double quotes, apostrophes, backslashes, reserved URL characters, emoji, diacritics and non-Latin text through import, JSON, search, UI, CLI and export. Preserve display text and safe rendering; no malformed JSON/URLs or destructive sanitization. | QRY-03, APP-06 | Unit + contract |
| A15 | Parse valid/invalid MQL with types, quoted literals, nesting and unsupported fields. Produce useful errors, bounded execution and parameterized queries. Reject SQL injection and excessive complexity; every Dynamic Playlist uses the validated definition. | QRY-04, QRY-05 | Unit + integration |
| A16 | Two users open the same public personalized Dynamic Playlist with different favorites/ratings. Each sees their authorized state; caches cannot leak the other result. Aggregate fields require the explicit cross-user visibility policy. | QRY-05, PLY-06, AUT-06 | Integration + client |
| A17 | Traverse random/dynamic pages with overlapping Release memberships and multiple credits, while data changes. Follow the declared seed/snapshot policy; no join-induced repeat weighting, accidental skips or silent session invalidation. | QRY-06 | Integration |
| A18 | Ingest known/unknown/absent genre values and Christmas content. Use the pinned registry/mapping without uncontrolled genre creation. Automatic playback respects the user's exclusion; explicit search/play remains available. Untagged content is not falsely promised detectable. | QRY-07, QRY-08 | Unit + client |
| A19 | Create a concert playlist with acts, sections and an intentional repeated Track. Reorder, merge a referenced Track, and export/import. Preserve separate entry IDs, order, sections and repetitions. | PLY-01, PLY-03 | Integration + client |
| A20 | Import a set list with a cover by the performing Artist, an unavailable cover, and an ambiguous title. Resolve deliberately; do not substitute the original Artist or a live Track silently. Preview create/append/replace; retries do not append twice. | PLY-02, PLY-03, PLY-04, APP-05 | CLI + integration |
| A21 | Export a Dynamic Playlist definition and a separate evaluated snapshot, then import into another instance with different canonical IDs. Preserve meaning, resolve namespaced evidence, and report unsupported fields/ambiguous targets rather than misusing foreign IDs. | PLY-05, USR-04 | Contract + integration |
| A22 | Import duplicate legacy favorite observations, replay the request, apply a newer explicit unlike, and reimport the older snapshot. Maintain one state per user/Track, preserve reliable newer intent, report uncertain chronology, and keep unresolved entries pending. | USR-01, USR-04 | Integration |
| A23 | Import cumulative counts plus overlapping individual events, then retry and import a changed snapshot. Do not add overlapping evidence blindly or fabricate dated plays. Preserve legitimate repeated listens and reconcile declared coverage. | USR-05, ECO-03 | Integration |

## Inbound, providers, storage, and media

| ID | Scenario and required result | Requirements | Primary layer |
|---|---|---|---|
| A24 | Discover a file still being copied, an atomic-completion input, a changed file, and repeated watcher/poll events across inbound points. Process only ready versions and retain safe custody; duplicate discovery does not duplicate effects. | ING-01, ING-06 | Integration |
| A25 | Process new, duplicate, upgrade, ambiguous and rejected inputs. Explain each media disposition and independent membership action with stage, stable reason code, timing and correlation; skip unnecessary conversions without losing useful new memberships. | ING-03, ING-04 | Integration |
| A26 | Interrupt before/after durable object publication, Catalog commit and source cleanup. Recover to a valid playable reference or retained retry/review input; never expose a missing asset as successfully published or delete the only source. | ING-05, ING-06, ING-07, STO-04 | Failure integration |
| A27 | Normalize non-MP3 fixtures and inspect output; preserve existing MP3 fixtures unchanged. Confirm accepted bitrate/sample-rate profile, approved channel policy, metadata extraction, duration and seek behavior. An apparently higher bitrate alone does not trigger an upgrade. | AUD-01, AUD-05 | Media |
| A28 | Throttle/fail metadata and artwork providers, replace a local MusicBrainz-derived snapshot, and retry work. Respect provider-specific bounds and terms, retain working snapshot on failure, avoid duplicate requests, and keep resolvable local content playable. | ING-08, ING-09 | Adapter integration |
| A29 | Supply malicious/irrelevant metadata, invalid candidate IDs, model uncertainty, timeout and conflicting AI output. Treat input as data, enforce the candidate schema, retain deterministic/manual authority and privacy; AI cannot directly merge/delete content. | ING-10 | Unit + integration |
| A30 | Inspect migrations and representative payload writes. Reject binary columns/large objects and binary objects encoded as text/JSON. Validate media, fingerprint, provider and auth-object persistence all use compliant file references/scalar metadata. | STO-01 | Schema + integration/review |
| A31 | Use two volumes containing equivalent content; remove/replace a NAS mount during discovery/write and mark a volume locked. Global identity remains shared; no fallback local writes or inferred deletion; locking blocks new writes while valid reads remain available. | STO-02, STO-03 | Storage operations |
| A32 | Race a new membership or playback pin against reclamation; interrupt a move/delete; restore an asset while an old delete owner exists. Lifecycle/ownership rules prevent dangling refs, use-after-delete and stale unlink of a new location generation. | STO-04, STO-05 | Failure/concurrency integration |
| A33 | Start playback and later range requests, then change preferred media. The active playback session stays on its selected immutable revision; new playback can select the upgrade. Release/shared membership does not create inconsistent ranges. | AUD-02, STO-04 | Media + client |
| A34 | Request raw/full-quality and supported reduced-bitrate compatibility streams, prefetch, and retry. Preferred audio remains intact; derivative keys include recipe/asset policy; cache growth is bounded; byte fetching does not create plays. | AUD-02, AUD-03, AUD-04, STO-05 | Media + compatibility |

## Applications, authentication, and compatibility

| ID | Scenario and required result | Requirements | Primary layer |
|---|---|---|---|
| A35 | Build/deploy API, admin and auth UI independently. API serves no UI bundle; account flows work without admin deployment. Listener/editor/admin capabilities are enforced server-side; CLI cannot bypass them with direct database access. | APP-01, APP-02, APP-03, APP-05, AUT-06 | Deployment + client |
| A36 | Exercise Google/provider linking, passkey enrollment/assertion, magic-link consumption and recovery. Preserve one Melodee user, use issuer/subject identity, reject unsafe email-only linking, replayed challenges and missing/untrusted recovery proof. | AUT-01, AUT-02, AUT-03, AUT-07 | Security |
| A37 | Race assertion/enrollment with revocation, lose a refresh response, refresh concurrently, replay an old credential, and restart between file publication and metadata commit. No stale security-state overwrite, duplicate grant, silent replay acceptance, or fallback to older revoked object state. | AUT-01, AUT-04, AUT-07 | Security + failure integration |
| A38 | On actual Android and desktop clients, sign in, unlock with biometrics/OS protection, prefetch, background playback, Android Auto and refresh/revoke. Authorized background playback works within policy; native flows use appropriate browser/PKCE behavior and protected credential storage. | APP-04, AUT-04, AUT-05, AUD-02 | Real-device client/security |
| A39 | Test each supported OpenSubsonic/Jellyfin client/version against the selected credential mechanism, revocation and reduced scopes. Unsupported login modes fail usefully; no claim that irreversible password hashes verify arbitrary MD5(secret+salt) challenges. | AUT-08, ECO-01, ECO-02 | Compatibility/security |
| A40 | Validate OpenAPI responses, meaningful errors, stable IDs/redirects, paging, stale revision edits and idempotent mutations. Identical retry intent produces one effect; changed intent under the same request key reports conflict. | APP-06 | Contract + integration |

## Jobs, notifications, and operations

| ID | Scenario and required result | Requirements | Primary layer |
|---|---|---|---|
| A41 | Compete for the last per-type/global/resource permit across supported workers, reduce a limit during admission, pause at zero, and restart. Use current policy at the atomic admission boundary; drain existing work and reconstruct reservations without exceeding effective limits. | OPS-01, OPS-02, OPS-03 | Concurrency integration |
| A42 | Expire a lease while CPU/subprocess/NFS work may continue, then attempt retries and stale publication. Fence stale effects and account for surviving physical work; do not endlessly spawn replacements beyond configured capacity. Cancellation honors safe boundaries. | OPS-01, OPS-03 | Failure integration/operations |
| A43 | Disconnect/reconnect progress subscriptions, crash after business commit, and retry outbox consumption. Recover durable internal notification/state effects without duplication; external SMTP/Telegram uncertain-send outcomes follow documented bounded retry/dedupe policy and may produce duplicate delivery. Refresh transient progress from a snapshot; do not retain every update forever. | OPS-01, OPS-05, OPS-10 | Integration |
| A44 | Configure in-app, SMTP and Telegram notifications for authorized recipients; induce a provider rate limit and repeated failure burst. Group/dedupe/retry within policy, expose delivery status, protect secrets and avoid leaking another user's data. Webhooks are absent from Core claims. | OPS-04, OPS-05 | Integration + authorized operations |
| A45 | Change runtime configuration with revision conflicts and secret references, inspect health/metrics/logs and sanitized diagnostics. Distinguish missing optional provider/NAS degradation from fatal dependencies, document restart-required values, and expose no raw credentials. | OPS-06, AUT-07 | Operations/security |
| A46 | Deploy the documented container/platform matrix with explicit mounts and least privilege; run migration preflight and version compatibility checks. Independent UI updates remain within published API compatibility; unsupported configuration fails actionably. | OPS-07, OPS-09, ENG-05 | Deployment |

## Production cutover and quality

| ID | Scenario and required result | Requirements | Primary layer |
|---|---|---|---|
| A47 | Traverse compatibility search/Release/favorite/playlist results containing aliases of the same Track. Every fresh response projects canonical state; stale client-cache behavior is qualified. Old aliases remain valid as specified through membership removal/merges, and playlist repeats survive. | ECO-01, ECO-02, ECO-05 | Real-client compatibility |
| A48 | Report native and protocol listening events, including alias/canonical retries, seek/stop/complete, repeated independent listens and prefetch. Apply declared qualifying-play policy, preserve event idempotency and canonical chart attribution, and protect personal history. | ECO-03, ECO-05, AUD-04, USR-05 | Client + integration |
| A49 | Create a public share and open its chosen browser/client surface without admin access. Enforce exact scope, membership policy, expiry and revocation; prevent unrestricted Catalog/path access and private user-state leaks, including cache/grant edge cases. | ECO-04, AUT-06 | Security + client |
| A50 | Run representative ingestion/search/cover workloads at 40,000 and approximately 600,000 Tracks, with duplicate inputs, credits/memberships, warm/cold 100+ covers, NAS contention and ongoing playback. Meet declared budgets or document a release-blocking gap; report real resource usage and latency distributions. | STO-06, ENG-01, ENG-03 | Scale/soak |
| A51 | Exercise retention/cleanup on a long-running workload, then inspect relation/index/cache/queue growth. Preserve canonical state, necessary correction evidence and sole-copy pending work while removing expired operational detail; no uncontrolled binary/payload storage. | CAT-11, STO-05, OPS-10, ENG-01 | Scale + operations |
| A52 | Restore onto clean infrastructure from the chosen consistent backup set: database, authoritative media, protected auth objects/keys/config and required pending work. Preserve IDs/state, enforce session rollback policy, and prove readable media and account recovery before accepting restore. | OPS-08, OPS-09 | Operations/security |
| A53 | Rehearse read-only historical ingestion, partial state reconciliation, final delta/freeze and cutover. Verify source unchanged; review canonical mappings/unresolved counts; handle writes after switching and demonstrate the documented recovery procedure. | ENG-04, USR-02, USR-04, OPS-08, OPS-09 | Migration operations |
| A54 | Run the published default unit command and inspect dependencies/timing. No real database/network/encoder/load dataset in the unit path; broader suites are independently selectable. Record reference-machine budgets, selected licenses/platforms and supported feature matrix. | ENG-02, ENG-05 | CI/release review |

## Quality assessment and admission

| ID | Scenario and required outcome | Requirements | Primary layer |
|---|---|---|---|
| A55 | Validate empty, unreadable, non-audio mislabeled, truncated, unsupported and short valid source fixtures; final output validation failure cannot publish or replace preferred media. Reusing verified inspection follows the declared policy. | MQS-01, MQS-02 | Media + integration |
| A56 | Accept one-character and emoji Track/Release titles, quotes and valid 1,000-character boundaries; reject blank/over-limit without silent truncation. Round-trip display through native API, MQL, CLI and UI. | MQS-03, QRY-03 | Unit + contract |
| A57 | Reject zero/negative/5,001/overflow positions; accept valid 5,000 and supported 02/12 parsing; one canonical Track has different positions on two Releases and no second favorite. Disc context and intentional repeats survive. | MQS-04, CAT-04 | Unit + integration |
| A58 | Missing/zero/implausible 3934 year, absent main Artist or unresolved credits block accepted publication until verified; correct canonical year survives reissue, and confirmed Various Artists owns Release without becoming Track Artist. | MQS-05, CAT-07 | Unit + integration |
| A59 | Resolve filename/directory/tag/NFO/CUE/M3U evidence with bounded safe parsing; SFV confirms checksum/inventory only; use validated Catalog facts where applicable. Missing/contradictory inputs go to review, not fabricated metadata. | MQS-06, MQS-09, ING-08 | Unit + integration |
| A60 | Exercise every flag, missing/contradictory status, sign/overflow and version. Required mask passes only with all required facts and no blocking concerns. Greater numeric mask is not a winner. | MQS-07, MQS-08 | Unit + schema |
| A61 | Score same evidence under same policy repeatedly; unknown/stale and version mismatch do not masquerade as comparable numbers. Equivalent metadata sources/mirror/retries do not boost score; manual lock wins. Same high scores cannot merge distinct Tracks. | MQS-08, MQS-09, CAT-10 | Unit + integration |
| A62 | Compare verified source/output MP3 facts, known lower-quality upconversion and lossless candidates; no automatic superiority from nominal bitrate, kHz or bit depth. Preserve existing MP3 without re-encoding. | MQS-10, AUD-01, AUD-05 | Media + calibration |
| A63 | Existing verified metadata plus equivalent incoming preferable audio produces one Track with better accepted media, preserved locked metadata/state; ties retain incumbent, invalid output and concurrent stale upgrade cannot switch reference; byte reuse may add membership. | MQS-11, MQS-08, USR-03, STO-04 | Integration + concurrency |
| A64 | Quality Explorer/API/CLI/MQL return authorized current score breakdown, reason, revision and unknown/stale states. Filter/export without per-row reinspection; reassess bounded cohort under new version without needless conversion or fabricated quality change. | MQS-12, MQS-13, STAT-05 | Integration + client |
| A65 | Review complete legacy C# field inventory against normalized ownership, import mapping, optional null/deferral, appropriate derived values and typed external ID namespaces; no binary payloads or copied denormalized table. | MQS-14, STO-01, ENG-01 | Schema + migration |

## Statistics and reporting

| ID | Scenario and required outcome | Requirements | Primary layer |
|---|---|---|---|
| A66 | For first S1 input publish, persist reportable outcomes/milestones with effect identity; restart after commit before response, verify exactly one committed effect and separate retry attempts. Work packet includes capture definition. | STAT-01, STAT-03, ING-07 | Integration + review |
| A67 | Catalog with shared/repeated memberships, credits, merged IDs, unavailable volume and new virtual content reports correct unique counts, membership counts, duration and active/unavailable scope; snapshot reflects actual historical growth. | STAT-02, STAT-09 | Integration |
| A68 | Process 18-item virtual collection (15 existing, 3 new); report disjoint terminal outcomes, 18 newly committed memberships where applicable, non-MP3 conversion savings only where eligible, distinguish attempts and effects after retry. | STAT-03, STAT-04, STAT-08 | Integration |
| A69 | Track TTP/TTS from discovery including readiness/queue/review, distinguish reuse vs new publication; overlapping stage spans not summed as wall clock, invalid clock delta flagged, failed item has no fabricated TTP; percentiles use valid mergeable samples. | STAT-03, STAT-09 | Unit + integration |
| A70 | Report quality distributions with unknown/stale counts, compare same policy cohort, change policy without media and show discontinuity not physical improvement; AIR acceptance/reversal cohort and unknown costs reported without asserting accuracy. | STAT-05, MQS-13 | Integration |
| A71 | Play a shared Track via two Releases and alias/canonical retry, then two separate intentional plays; count canonical events once, retain actual context, distinguish fetched bytes and unsupported duration, respect qualifying-play policy. | STAT-06, STAT-07, USR-05, AUD-04 | Client + integration |
| A72 | Import overlapping cumulative and dated history twice; no inflated count/duration; undated residual stays undated, late event recomputes occurrence bucket once, merges/splits preserve attribution evidence and chart coverage. | STAT-06, STAT-09, STAT-14 | Migration + integration |
| A73 | Show byte accounting for shared assets, derived caches, repeated import and verified reclaim; estimate avoided normalized bytes using declared model; detect shared capacity/unknown mounts and do not claim raw input bytes as actual physical savings. | STAT-08 | Integration |
| A74 | Run report aggregation twice and interrupt before/after checkpoint; effect totals remain stable, stale/dirty bucket exposed, snapshot/rebuild handles corrections and explicit history coverage. | STAT-09, STAT-14 | Concurrency + recovery |
| A75 | Load repeated artwork/API requests and progress events; metrics remain bounded, no per-request DB rows, restart/reset labeled, no mandatory metrics collector or external usage telemetry. | STAT-10, STAT-16, OPS-10 | Integration + scale |
| A76 | Authorized API/CLI/Admin returns matching report values/units/timezones, date range/drill-down/filters, stable pagination and CSV/JSON export; bounded export and cancellation preserve exact data. | STAT-11, STAT-12, STAT-13 | Contract + client |
| A77 | Test listener vs admin/editor cross-user access, community chart inference policy, cache partition, export, MQL and diagnostics; no private data or credentials in metric labels; unknown values not zero. | STAT-15, STAT-12 | Security + client |
| A78 | Finalize summaries before purging eligible details; pending/sole-copy/idempotency and correction evidence survive; restore consistent reporting facts and retained summary coverage after interruption. | STAT-14, STAT-10, OPS-08 | Operations + recovery |
| A79 | Benchmark 40K and 600K representative Track workloads, active ingestion/streaming/100+ covers plus quality/analytics queries and export; capture report storage/CPU/memory/write cost, lag and latency under approved resource budgets. | STAT-17, STAT-10, ENG-01, ENG-03 | Scale + soak |

## Release evidence and blocking conditions

Every production Core requirement must have passed evidence at the appropriate layer, or an explicitly accepted scope change recorded by the user. A failed canonical-state, identity, authorization, publication, restore, or compatibility gate cannot be waived by a successful performance benchmark.

The release report identifies the client/version matrix, database/media corpus, measured budgets, restore rehearsal, open non-blocking limitations, and remaining backlog. Report the actual canonical Track count separately from input-file count. Do not imply that zero duplicate candidates means zero false merges; correctness review must include both forms of matching error.

The default development cycle runs the fast suite and targeted tests justified by the change. Complete media/security/contract/operations/scale qualification remains a release responsibility without turning every local edit into a 45-minute test run.


## Dynamic Playlist implementation evidence (DP-01–DP-05)

Accepted decisions: [ADR-0020](../../design/ADR/0020-dynamic-playlist-definitions-and-authority.md),
[ADR-0021](../../design/ADR/0021-bounded-dynamic-playlist-evaluations.md),
[ADR-0022](../../design/ADR/0022-community-rating-membership.md),
[ADR-0023](../../design/ADR/0023-dynamic-playlist-interchange.md) and
[ADR-0005](../../design/ADR/0005-dynamic-playlist-management.md).

| Acceptance | Implementation packet | Automated evidence |
|---|---|---|
| A15 | DP-02/DP-04 | MQL registry/parser unit tests; `dynamic_playlists` suite; HTTP `dynamic_playlist_definition_evaluation_and_export_http_contract` |
| A16 | DP-01–DP-04 | `personal_favorites_are_evaluated_for_the_requesting_listener_and_page_stably`; permission matrix unit test |
| A17 | DP-03 | `cap_one_hundred_across_four_pages_with_more_matches_and_top_played_order`; `canonical_merge_invalidates_a_frozen_evaluation_and_fresh_identity_deduplicates` |
| A21 | DP-05 | definition/snapshot export assertions; `import_preview_apply_replay_noop_conflict_and_acknowledgement`; fixture conversion unit tests |
| A77 | DP-01–DP-04 | `migration_lifecycle_authority_and_one_winner_concurrency`; HTTP anonymous/non-admin denial; private/no-store middleware |

The implementation is synthetic-fixture verified. Real corpus, retained client
devices and production qualification remain separate and are not claimed.
