# Melodee — implementation execution guide

**Guide revision:** 1.1 · **Governing design:** 0.2.0 · **Date:** 2026-11-29  
**Purpose:** Make delivery resumable, evidence-driven and autonomous across coding-agent sessions. This is a process companion, not a replacement design, a new set of product requirements, or authorization to modify production.

> **Revision 1.2 — implementation vs qualification.** The three completion
> dimensions are independent (see `AGENTS.md`): implementation, automated
> verification, real-world qualification. Missing qualification resources
> (real media, NAS, devices, provider credentials, private exports, scale
> corpus) do not block implementation or deterministic verification. Synthetic,
> deterministic infrastructure is the expected substitute. Circular packet
> dependencies below have been corrected: S1-01 is verifiable through domain and
> database tests, and S1-05 uses the validated S0-06 authentication mechanics
> rather than waiting for S3. Where a table entry still lists a qualification
> dependency, read it as qualification only.
>
> **Revision 1.1 — completion and commit policy.** The root [`AGENTS.md`](../AGENTS.md)
> now governs completion and Git operations. Where this guide or the continuation
> prompt below still shows local-commit or fast-check examples, `AGENTS.md`
> overrides them: the agent prepares the candidate change, runs the **complete,
> unfiltered** `python3 scripts/do-prechecks.py` gate against it, and hands the
> checked change to the repository-server commit workflow. The agent does not
> create commits, push, publish or deploy. `--fast`, `--only`, `--allow-offline`
> and `--allow-missing-tools` are diagnostic only and never completion evidence.

## 1. Read this first

The first assignment in [START-HERE.md](START-HERE.md) deliberately ended at S0-01. It worked as a bootstrap assignment. Repeating that assignment pattern for every subsequent packet is unnecessary. This guide supplies the enduring execution instructions; [IMPLEMENTATION-STATUS.md](IMPLEMENTATION-STATUS.md) supplies the durable cursor. The authoritative sequence and stage exits remain [IMPLEMENTATION.md](IMPLEMENTATION.md).

An agent must be able to resume from repository files alone: **inspect → select eligible packet → plan → implement → verify → review → record → continue**. A routine completion report is not a request for permission to start the next packet. The user decides product direction and consequential operational actions; the engineering agent handles ordinary design-conforming implementation.

### Sources of authority

| Source | Governs |
|---|---|
| `AGENTS.md` | Repository-wide rules and accepted contributor instructions |
| [DECISIONS.md](DECISIONS.md), [GLOSSARY.md](GLOSSARY.md), accepted ADRs | Settled constraints and terminology |
| [PRD.md](PRD.md), [SPEC.md](SPEC.md), `architecture/` | Required outcomes, technical contracts and subsystem ownership |
| [IMPLEMENTATION.md](IMPLEMENTATION.md), [START-HERE.md](START-HERE.md) | Original stage scope, gates, and S0 work packets |
| [ACCEPTANCE.md](ACCEPTANCE.md), [VALIDATION.md](VALIDATION.md) | Actual acceptance scenarios and technical evidence gates |
| This guide and [IMPLEMENTATION-STATUS.md](IMPLEMENTATION-STATUS.md) | Work decomposition, execution order, resumption and delivery evidence pointers |
| Current source, tests, Git history and actual commands | Evidence of what exists and what has been proved |

Follow the current user's instructions and accepted change control. Do not weaken an accepted requirement to simplify implementation. If the guide and an authoritative design document disagree, use the governing design, record the discrepancy and update the guide as needed. Historical C# and first Rust implementations are references, not specifications. The guide's proposed subpacket numbering, dependencies and execution conventions are process choices; all Axx, Vxx, Dxx and requirement IDs refer to existing baseline definitions. A mapped acceptance case is a target, not a claim of completion.

### Repository boundaries

The user's workspace is `~/src/melodee-project/`. Four public MIT-licensed repositories have been created and cloned there. Each has an independent Git lifecycle. The API repository owns ecosystem-wide architecture and contracts.

| Repository | Action |
|---|---|
| `melodee-api` | Start here; authoritative headless Rust/PostgreSQL service and design. Embed only justified Rust library crates, not UI bundles or mandatory additional services. |
| `melodee-cli` | API-only Rust CLI; begin once a usable versioned API contract and secured vertical slice exist. |
| `melodee-auth-ui` | Separate React/Vite/Mantine/React Router v7 frontend; auth/account flows follow validated contracts. |
| `melodee-admin-ui` | Separate React/Vite/Mantine/React Router v7 frontend; real operational/editor functions, not a consumer music player. |
| `melodee-android-app`, `meloamp` | Existing applications retained and adapted; locate/clone only when needed and authorized. |
| Legacy `melodee` and `melodee-rs` | Reference read-only unless explicitly authorized otherwise. Do not write to the legacy database, media, or repositories. |

Don't create a fifth repository for shared design or a separate deployed service per crate. Independent frontend build and deployment must be maintained. Do not couple sibling repos by requiring a local checkout for normal builds: publish/version contract artifacts by the chosen workflow; local development overrides are explicit. Record the actual revision/contract tested when a packet spans repositories. A path outside the API repository is not automatically writable merely because it exists; the launch authorization determines scope.

## 2. Execution policy for the coding agent

### 2.1 Start or resume

1. Determine workspace root and Git repository; inspect `git status --short`, current branch, recent commits, existing evidence, and local modifications. Never reset, discard, stash, force-push or overwrite someone else's work. Review the reported bootstrap increment in place; establish a safe checkpoint before layering work on unknown changes.
2. Read `AGENTS.md`, this guide, the status register, governing decisions and relevant architecture. Reconcile ledger entries with actual source and verification, not previous assistant assertions. Read the complete acceptance and validation text for the selected packet.
3. Revalidate the last completed local packet at the narrowest meaningful scope, especially after an interrupted session or dependency change. Mark stale evidence as such; do not rerun all large suites automatically.
4. Pick the earliest **eligible** packet from the register in dependency order. A packet is eligible when its required predecessors and its *scope-specific* validation dependencies are satisfied. A later production qualification gate may remain open only if the current work cannot invoke the unqualified behavior. If several packets are eligible, prefer the critical path to a working canonical ingestion-to-playback slice.
5. Write a concise plan in its packet evidence record (section 3), then do the work. For routine internal choices within the accepted constraints, decide using evidence, document the choice, and proceed. Do not ask for permission simply to write an internal interface, choose a compatible library, add an appropriate index, or run isolated development tests.

### 2.2 Execute and continue

- Work in coherent, small, observable increments. Finish each scoped implementation rather than adding broad placeholder APIs, unused traits, speculative crates or test-only code advertised as production-ready.
- Make a bounded spike when the design calls for one. State hypothesis, experiment, measured result, failure modes, supported scope, and the contract selected. A spike may prove only an initial subset. Do not silently promote a spike, synthetic score, or test-auth bypass to production behavior.
- Implement positive and negative cases, retry/idempotency, permission enforcement, binary-free persistence, useful structured logging, and reporting capture where applicable. Instrument the source of business effects before real inputs enter the system. Keep facts separate from per-attempt diagnostics.
- Run the narrowly relevant tests during development, then the scoped gate(s) and fast checks. Verify actual source code and durable state, not just mock outputs. Ensure that an unimplemented suite explicitly reports not implemented rather than successful. Fix failures attributable to the packet; do not disable tests to turn the build green.
- Review the diff against the actual specification, then independently review high-risk changes when a reviewer is available. Record actual findings, remediation and re-verification. Never describe self-review as independent review. Independent security review and real-client qualification remain required where the baseline says so.
- Update `IMPLEMENTATION-STATUS.md`, the packet evidence, relevant technical gate status in `VALIDATION.md`, actual user docs and changelog. Preserve normative acceptance text. Continue to the next eligible packet **in the same session** when possible, within the user's authorized execution scope. Do not stop merely to emit another status summary or request a new prompt.

### 2.3 A session is finite; progress is durable

If the runtime/context limit is approaching, finish or safely checkpoint the current packet, preserve commands and evidence, and identify the next exact operation. Do not imply that the agent is working after the session has ended. A fresh session can use the same continuation prompt without rediscovering the architecture. If a packet cannot be finished, label it `IN_PROGRESS` or `BLOCKED` with exact remaining steps and files; do not declare success just to produce a clean handoff.

Do not consume unlimited tokens rerunning a failed approach. Investigate actionable failures, try a bounded alternative, and record a precise blocker if the dependency cannot be resolved. Work on other eligible packets without weakening or bypassing the blocked invariant. A blocked dependency blocks its dependents, not necessarily every independent task. Record progress at packet boundaries and communicate material blockers, not every command.

### 2.4 Decisions the agent may make vs. decisions requiring the owner

| Proceed independently within approved scope | Stop for an explicit owner decision or authorization |
|---|---|
| Select a license-compatible implementation dependency after verifying toolchain, actual license and behavior; document alternatives and evidence. | Change an accepted decision, remove a Core requirement, accept a prohibited binary-persistence workaround, or accept an unapproved license obligation. |
| Design normalized tables, keys and constraints; prove schema, queries, retries and resource usage on disposable test instances. | Touch a non-disposable database, reset data outside the isolated test environment, alter the historical C# source or original media, or permanently reclaim actual user assets. |
| Close a technical validation gate when its stated evidence and required acceptance checks pass; record scope and residual limitations. | Accept a known false-merge/security/data-loss risk or waive a release-blocking validation gate. |
| Run synthetic media, local unit/integration/contract checks and isolated bounded experiments; adjust candidate thresholds based on a labeled corpus. | Apply new unqualified matching/upgrade thresholds automatically to real collections, use private exports outside a protected workflow, or send real data to external AI/providers without authorization. |
| Choose implementation details that preserve the agreed user-facing contract; create application docs from verified behavior. | Establish a new external/public identity, new repository, external account or paid service, or change product behavior beyond the agreed design. |
| Prepare a scoped, attributable candidate change, run the full gate and hand it to the repository-server commit workflow. | Create commits locally, push/publish, create remote branches or tags, release images/packages, deploy, send real notifications, perform production credential changes or cut over without authorization. |

A routine S0/S1/S2 boundary is an **evidence gate** for qualification, not a
mandatory conversation and not a block on independent implementation. A
partially qualified stage does not prevent implementing subsequent packets whose
implementation dependencies exist. A routine S0/S1/S2 boundary is otherwise not a
mandatory conversation with ChatGPT. If the evidence is sufficient for the next isolated increment, proceed. S6 real-library migration, public exposure of unqualified auth, destructive media cleanup and production cutover are distinct operator approvals. If required real hardware, devices, provider credentials, test storage or hosted CI are unavailable, record the exact condition and how to reproduce the pending check; never substitute fictitious evidence. A passing local gate does not authorize a commit, push or deployment; the repository server performs commits under the owner's convention.

## 3. Work-packet evidence and status

Use one short evidence record per packet at `design/evidence/implementation/<packet-id>.md` (reuse the existing `design/S0-01-BOOTSTRAP.md` for S0-01; no need to duplicate it). Record larger sanitized artifacts only when they are necessary to reproduce a result. Do not commit real account exports, raw credentials, private paths, provider keys, copyrighted test music, or verbose production logs in public repositories. Use synthetic/licensed fixtures. Keep `docs/` user-facing; engineering work records belong under `design/`.

Required content, concise but substantive:

```markdown
# Sx-yy — Packet title
Status: IN_PROGRESS | VERIFIED | BLOCKED
Base revision / dirty-worktree context:
Implemented revision or exact tree state:
Predecessors and supported scope:
Affected Dxx / requirement IDs / Axx / Vxx:
Plan and observable outcomes:
Implementation choices, rationale and rejected alternatives:
Tests (exact commands, environment, exit status, observed results):
Failure/concurrency/security cases and negative tests:
Reporting effects (grain, identity, timing, retention) or N/A with reason:
Performance evidence and measurement conditions, if applicable:
Review (reviewer, scope, findings, fixes, recheck; distinguish self-review):
Remaining gates and precise blockers:
Next eligible packet or exact resume step:
```

Keep the packet record and register truthful. `VERIFIED` means the packet's scoped definition of done is supported by evidence, including required review. It does **not** mean every mapped full-system acceptance case or later validation gate has passed. Use `REPORTED` only for inherited, unverified claims; `NOT_STARTED`, `IN_PROGRESS`, `BLOCKED`, `VERIFIED` and `HOLD` (authorization required) for delivery state. `VALIDATION.md` is the gate authority: preserve closure criteria and record actual phase/scope/evidence as `OPEN`, `PARTIAL`, or `CLOSED` with limits. Do not treat partial evidence as complete closure. A gate spanning local and NAS storage, or a prototype and production auth, is partial until the complete advertised scope passes. If the source currently uses another convention for gate status, extend it consistently rather than replacing the register.

For each Axx, record which behavior and environment the test actually exercises, whether it is partial/passed/failed/not run, and a link or reference to test code and results. At stage exit, consolidate executed and pending Axx into the stage record. At S6, reconcile **all** baseline requirements and acceptance cases with actual passing evidence; the design-only requirement-coverage JSON is not execution evidence. At packet completion, update the ledger's `Next` pointer to the first eligible task (or a precise blocked state), and write a short note for the next session. Use one packet in progress per agent; if parallel agents are authorized, agree disjoint paths, coordinate schema/API ownership and serialize updates to the status register. No silent overwrite of another agent's work.

### Verification tiers

| Tier | Run when |
|---|---|
| Targeted pure unit tests | Continuous development; no DB, network, real FFmpeg, sleeps or large datasets. |
| Fast local suite + format/lint/check | Before closing routine packets; record warm runtime independently from compile time. |
| Database integration, migration, concurrency | Schema/transaction/coordination changes using disposable PostgreSQL only; never claim proof from mocked SQL. |
| Media and storage failure integration | Real synthetic audio and isolated filesystems; approved NAS/NFS tests where needed. |
| API contract/client/security | DTOs, adapters, auth, authorization, Unicode, replay and client behavior; real devices/clients for advertised support. |
| Performance/scale/soak/migration/restore | Dedicated stage/release jobs; 40K/600K only when qualified, not in normal `make test`. |

Use existing Makefile commands if available. Add distinct meaningful test targets as implementation needs them. A successful in-process 2,000-request health smoke test is not a scale test of the Catalog. Track warm test runtime and resource consumption; keep the fast suite fast. The old 45-minute loop is not acceptable. Measure budgets with declared hardware, dataset, dependency versions and cache/workload conditions (see `VALIDATION.md`); do not turn example numbers into achieved SLAs. Preserve security and correctness even when benchmark results require optimization.

## 4. Delivery packets and dependencies

This decomposition makes the accepted S0–S6 plan actionable. Read full specs and referenced Axx/Vxx before implementation; the compact packet exit descriptions below do not replace them. Dependencies listed are minimum edges; stage exits and any actual safety prerequisites also apply. Work remains serial by default. A later gate may have independently executable work even when the current packet's real-environment validation is blocked. Record it rather than skipping prerequisite behavior. P0/P1 refer to the original Core/cutover scope, not new product priorities. All packets run against isolated development environments until the explicit S6 approval boundary.

### S0 — Foundation and risk spikes

Keep the original seven IDs from [START-HERE.md](START-HERE.md). Their exits describe initial scope and do not imply full production closure of the gates.

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S0-01 Bootstrap | — | Verify existing minimal headless build, config, logs, liveness, graceful shutdown, CI authoring, dependency licenses, and separated suites. Record hosted CI, multi-arch, pinned helper and real budget gaps. Do not manufacture missing Catalog/readiness/media features. | A01, A54 (bootstrap scope); V20 partial |
| S0-02 Identity and relational contracts | S0-01 | Pure domain boundary, internal/public ID rationale, normalized Catalog DDL and constraints, source/evidence namespaces, redirect/split and lock semantics, reserved Various Artists, disposable DB integration, schema footprint method and PostgreSQL search plan. Coordinate MQS/report/storage schema contract rather than prematurely committing final tables for all domains. | A01, A03, A06, A09, A11, A30, A40, A65 (initial scope); V01–V05 |
| S0-03 Required validation and MQS | S0-02 | Typed admission facts, Unicode and number/year rules, independent versioned masks, per-field provenance, deterministic reference rubric, source/output distinction, labeled comparisons and calibration plan. Score does not establish equivalence. No automatic upgrade unless relevant V23 evidence closes. | A55–A65 (pure/initial scope); V01, V12, V22–V24 |
| S0-04 Reporting contracts | S0-02, S0-03 | Confirm metric dictionary and grain, effect vs attempt IDs, time milestones, outcome categories vs membership actions, coverage/privacy, compact source-capture schema and replay-safe synthetic tests. Define scrobble identity early. No real corpus yet. | A66–A79 (contract scope); V25–V26 |
| S0-05 Storage spike | S0-02 | Verified volume identity, deterministic file refs, safe staged/atomic publication, crash recovery, old-owner fencing, active asset pin vs reclaim, binary-free DB references, local and supported NAS/NFS limitations. Media profile verification spike where needed. | A26–A27, A30–A33 (spike scope); V04, V11–V12 |
| S0-06 Auth spike | S0-02, S0-05 (protected object boundary) | Threat model, passwordless fixed-client flows and protected credential persistence, browser/PKCE, Google/passkey/magic-link and recovery experiments, real-client OpenSubsonic/Jellyfin auth matrix; prove replay, revocation, refresh loss/concurrency; identify license/security gaps. No UI embedded in API. | A30, A35–A39 (spike scope); V06–V07 |
| S0-07 Job/resource spike | S0-02, S0-04 | Durable logical job/attempt, scheduling, atomic global/per-type/resource permits, fencing, restart, pause/drain, surviving subprocess/I/O accounting. Demonstrate race tests in disposable environment. | A41–A43 (spike scope); V16 |

**S0 exit:** per baseline, accepted constraints encoded, initial relational/API contracts, threat model/client matrix, initial labeled fixtures, real fast feedback, and sufficient evidence for the next isolated S1 slice; explicitly bound remaining V01–V07, V11, V16, V20, V22–V23, V25 work. Not a blanket gate waiver. No production ingestion, no production authentication claim. Report source-capture schema compatibility, not speculative metric tables.

#### Immediate assignment: S0-02

The prior agent reported S0-01 locally complete, with no commit/push/deployment. Before beginning, inspect the actual diff and `design/S0-01-BOOTSTRAP.md`, verify the baseline checksum workflow and rerun only the relevant fast checks. Preserve existing user modifications. If verified, hand the checked tree to the repository-server commit workflow (or, for a historical record, leave it intact and record the tree state) and advance.

1. Read `architecture/01-catalog.md`, `03-storage-and-media.md`, `09-mqs.md`, `10-statistics-and-reporting.md`, the relevant ADRs and V01–V05. Establish exact supported schema and public/internal ID semantics in a small decision record. Compare compact integer IDs plus public UUIDs with reasonable alternatives; do not hardcode a candidate strategy without checking constraints and measured implications.
2. Establish a narrowly scoped pure domain crate/module; if a `melodee-domain` crate is selected as reported in bootstrap needs, it has no Axum, SQLx, filesystem, network or auth-client dependencies. Do not create every future crate preemptively. Define typed Artist/Release/Track, credit and membership contracts with valid domain invariants and no ambiguous `Song`/`Album` native terminology.
3. Draft relational contracts and initial forward migrations for the slice: exactly one main Release Artist (including reserved system Artist), canonical Track independent of membership, structured credits, true homonyms/aliases, stable identifiers, asset references and appropriate normalized ownership. A global unique normalized Artist name is prohibited. Use scoped claims/concurrency design rather than check-then-insert alone. Record deletion/redirect/merge/split semantics; prove only what's implemented, and leave unresolved pieces visible. Do not prematurely create unused auth/reporting/MQS tables; establish the required interface and coordinate the actual schema in S0-03/04/05/06.
4. Add a separately gated real-PostgreSQL test/migration command and explicit destructive-test safety fence. Use a purpose-built disposable DB; verify its identity before dropping/recreating anything. Never default to an existing server or user database. If PostgreSQL isn't available, provide a reproducible isolated harness and mark database proof pending. Pure unit tests remain infrastructure-free.
5. Demonstrate constraints, representative read/write paths, actual migration behavior, no binary payload persistence (including encoded blobs), safe bound parameters, Unicode/quotes, reserved Artist and true same-name Artist tests. Verify SQL plans and establish a size-accounting method (tables/indexes/TOAST separately; WAL/backups separate) on a small synthetic fixture; 40K/600K measurement stays later. Test the identity contention mechanism when implemented; do not close V03 merely because a unique constraint passes.
6. Establish explicit server/contract versioning distinct from design 0.2.0. Verify licenses for new resolved dependencies, record required follow-up for toolchain/CI compatibility. Preserve and update actual contributor instructions, test targets, evidence, changelog and status. Continue to S0-03 and S0-04 when eligible. Run S0-05/06/07 as their prerequisites permit. Do not wait for another chat prompt after successful local work.

### S1 — Canonical vertical slice (prove the product)

Depends on scoped S0 exit. Use synthetic fixtures, one verified local volume initially, and a secure bounded worker scope. Incomplete release-scale gates may remain open only within declared supported test scope. The first real corpus import must have source-captured reporting; real upgrades require validated MQS policy.

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S1-01 Catalog persistence | S0-02 (implementation); S0 exit for stage qualification | Complete necessary normalized relational constraints, canonical identity resolver, concurrent claims, aliases/redirects, typed credits, memberships and stable favorites. Verify with domain and PostgreSQL tests: equivalent inputs, homonyms, concurrent claims, favorites surviving asset/membership changes. End-to-end ingestion proof belongs to S1-04. | A01–A03, A06, A09–A11, A30, A40, A65; V02–V05, V24 |
| S1-02 Verified media and admission | S1-01, S0-03/05 | Implement inspection and mandatory facts, source hashes/fingerprint evidence, supported-media validation, output verification, storage publication/pins/recovery. Normalize accepted non-MP3 to 320 kbps CBR at 48 kHz, preserve existing MP3, no transcode of unnecessary duplicate inputs. | A08, A24, A26–A27, A30, A32–A33, A55–A62; V04, V11–V12, V22 |
| S1-03 Work execution and source capture | S1-01/02, S0-04/07 | Durable claims, permits and fenced attempts, transactional outcome/milestone/effect persistence, retry/restart correctness, basic metrics/logging; no per-request DB telemetry. Before real ingestion, prove capture and effect replay. | A24–A26, A41–A43, A66–A69, A75; V16, V25–V26 |
| S1-04 CMA + MQS ingestion | S1-01/02/03 | End-to-end discover/ready/inspect/resolve/reconcile/publish; required field failures retained for review; exact duplicates reuse; independent metadata/audio/membership action; canonical original+reissue+delta and Virtual Release with exclusives, including absent originals; tie/lock keeps incumbent. Use validated scope only. | A02, A04–A08, A10–A12, A25–A27, A55–A63, A66–A69; V01, V03, V22–V25 |
| S1-05 Secured native API | S1-01, S0-06 (validated spike mechanics); S1-04 for ingestion integration, S3 for production qualification | Native versioned contract, authenticated browse/search/stream/favorite, paging and errors, permission enforcement, stable IDs and conditional mutations. Direct range streaming with immutable asset revision. Establish actual play-event contract; fetching alone not a play. No production auth bypass or embedded UI. | A01, A12–A14, A33, A35, A40, A67, A71 (scope); V05–V07, V12, V25 |
| S1-06 CLI start and first vertical proof | S1-05 | If sibling work authorized, minimal independent `melodee-cli` using API only, version negotiation and secured test auth/search/inspect/health; prove baseline flagship with preserved favorite across audio upgrade/Virtual Release, duplicate/concurrent/crash cases, and captured reporting. Record unsupported operations honestly. | A04–A06, A11–A12, A14, A25–A27, A30, A33, A35, A40–A42, A54–A63, A66–A69; V01–V05, V11–V12, V16, V20, V22–V26 (scope) |

**S1 exit:** demonstrate original Release, equivalent later source, three delta Tracks and Virtual Release with exclusives; stable IDs/favorites; no duplicate audio or identities; correct effect counts; real authorized streaming and search immediately on commit. Recover tested failure windows. Verify required gate scope before enabling the corresponding operation. Document initial timings/storage footprint and limits. No broad Admin UI or unrelated feature work before this proof.

### S2 — Reliable ingestion, multi-volume media, metadata, and administration

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S2-01 Identity correction and review | S1 exit | Resolve credit aliases, classifications, ambiguity, negative/manual decisions and review queue; protected field/asset locks; audited safe merges/splits and alias/state preservation, including legacy compatibility contract readiness. | A02–A11, A25, A58–A63; V01–V03, V22–V24 |
| S2-02 Multi-volume lifecycle | S1 exit | Multiple inbound and physical Storage Volumes, lock/priority/free-space/mount identity, NAS failure isolation, safe cross-volume move and reclamation races; quarantine/retry and safe custody. No logical Library permissions. | A24–A26, A30–A33, A51, A73; V11, V16 |
| S2-03 Metadata and artwork providers | S2-01, S2-02 | Local MusicBrainz-derived DecentDB adapter, safe snapshot replacement, approved iTunes/Spotify/online/artwork adapters per validated terms and configuration; bounded cache/throttle/retries, manual locks and nonblocking enrichment. No raw payload persistence loopholes. | A10, A12, A28, A30, A59, A61; V04, V10 |
| S2-04 Optional AIR and calibrated MQS | S2-01, S2-03 | Structured candidate-bound AI, schema/validation/timeout/negative decision tests, no AI-only deletion; calibrate MQS and match policy on labeled media; comparable revisions, incumbent margin and uncertainty. Reassess without unnecessary conversion; approved scopes only. | A07–A08, A10, A29, A55–A65, A70; V01, V22–V24 |
| S2-05 Jobs, operations and covers | S2-02 | Full per-type/global/resource job admission, pause/drain/retry/cancel, schedules, SSE and transient progress, health/metrics; image variants, cache bounds, versioned URLs, authorization and 100/250/500 cover measurement; active playback capacity protected. | A31–A34, A41–A43, A45, A50–A51, A75; V11, V13, V16, V20 |
| S2-06 Catalog and operational reporting | S1-03, S2-02/04/05 | API/CLI quality, Catalog, ingestion, CMA, AIR, storage and provider reports; idempotent rollups, coverage/staleness/version, safe CSV/JSON and bounded queries; audit retention and no request-row telemetry. | A64–A70, A73–A77, A79 (scope); V24–V27 |
| S2-07 Admin UI and CLI management | S2-01/05/06, secured native API | Independent Mantine Admin frontend (mock for development only; actual API search/actions in acceptance), editor/admin authorization, global search, review, quality, jobs per-type controls, storage, providers, reports; CLI parity. Establish visual design and contract pin; no ordinary listener player. Use validated auth scope; production auth later S3. | A01, A10, A13–A14, A35, A40–A45, A64, A76–A77; V19, V27 |
| S2-08 40K qualification | S2-01–07 | Use authorized disposable copy/representative corpus; record identity precision and rejected cases, actual storage accounting, ingestion stage/TTP/TTS, mixed workload playback/cover/search, quality/report overhead, worker/NAS failure recovery. Tune measured bottlenecks; no loss of real source. | A50–A51, A79 (40K scope), relevant previous Axx; V01, V05, V11–V13, V16, V20, V22–V27 |

**S2 exit:** representative 40K rehearsal and usable operational/review/search functions, validated scope of unattended MQS upgrades, bounded resources and useful logs, no provider-dependent stall for valid local content. Do not call synthetic 40K records proof of actual 40K media ingestion. If corpus or hardware unavailable, record partial qualification and keep S2 exit open; independent S3 work may continue.

### S3 — Production authentication and retained clients

Per the accepted plan, S3 can overlap S2 after S0 contracts stabilize. Prefer the smallest dependency that supplies an actual secured API; full stage exit requires real-device and security evidence. Do not expose an unqualified authentication prototype publicly.

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S3-01 Auth engine qualification | S0-06, S1-05 | Finish native stable accounts, Google, passkeys, magic links, recovery, linking, hashed/opaque sessions, scoped tokens, server authorization and protected filesystem objects. Validate one-time challenges, CSRF/PKCE, replay, lost refresh/revocation races, security review and supported compatibility credentials. | A30, A35–A37, A39, A45; V06–V07 |
| S3-02 Separate auth UI | S3-01 | React/Vite/Mantine independent account frontend, login/enrollment/recovery/device controls and safe browser cookie/redirect flows; works without Admin UI. Build and exercise real API; no token leaks, no fake login. | A35–A37, A45–A46; V06, V19–V20 |
| S3-03 Native/CLI authorization flow | S3-01/02, S1-06 | Fixed registered client/browser flow and PKCE, supported headless/device or documented alternative per validated scope, scoped automation token, secure client storage and revocation; no direct DB CLI access. Initial secured CLI C3 integration may use the explicitly guarded disposable scoped test credential from S1-06; full native CLI auth remains this packet/C4. | A35–A40; V06–V07, V19 |
| S3-04 Retained Android and Meloamp adaptation | S3-01/02, S1-05 | Refactor actual existing clients (authorized sibling checkouts), preserve UI/playback stacks, Android Auto biometric unlock, background refresh, temp cache/prefetch, direct audio, stable queue/position; verify real devices and safe Electron storage backend. | A13–A14, A33, A35, A38, A40; V06–V07, V12 |
| S3-05 Security/client exit | S3-01–04 | Independent security review and actual supported login/client matrices; qualify permission/revocation/recovery and background playback. Fix findings; clearly separate untested modes from support. | A35–A39, A45–A46; V06–V07, V19–V20 |

### S4 — Query, playlists, listener state and charts

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S4-01 MQL and Dynamic Playlists | S1-05, S2-06, qualified auth scope | Typed grammar/registry, validation, compiled parameterized query, bounded execution, user context/privacy, versioned saved definitions, random seed/snapshot semantics and export definitions vs snapshots. API/CLI/Admin discovery and consumer adaptation. | A15–A17, A21, A64, A76–A77; V09, V27 |
| S4-02 Static/concert playlists and genres | S4-01 | Ordered entry IDs, deliberate repeats/sections, performer and cover-aware import preview, ambiguity/missing handling and explicit create/append/replace, portable formats. Fixed ID3-derived Genres including Christmas, per-user automatic exclusions with explicit play unaffected. | A18–A21, A14, A40; V09, V18–V19 |
| S4-03 User-state portability | S1-01/03, S4-02 | Namespaced legacy mappings, current-user/authorized import/export, pending resolution, safe defaults, newer unlike/rating conflicts, summary/event overlap and idempotent retry; synthetic fixtures then protected authorized export rehearsal. Do not fabricate dated plays. | A09, A21–A23, A72, A77; V08, V25–V26 |
| S4-04 Native scrobbling, charts and listening reports | S1-03/05, S4-03 | Authoritative qualifying event policy, accepted native playback events and unique history, actual Release context, Artist attribution, time windows and coverage, personal/community charts, late corrections and snapshots; no fetch/prefetch plays. MQL personal fields and reports, CLI/Admin/client parity. | A16–A18, A23, A48 (native), A67, A71–A78; V14, V25–V27 |
| S4-05 Listener-state and query exit | S4-01–04, relevant S3 client work | Run integrated concert, favorites, repeated import, late event, privacy, and MQL/dynamic shuffle tests across authorized clients; pending entries visible, exact results and scope documented. | A13–A23, A43, A48 (native), A64, A71–A77; V08–V09, V14, V18, V26–V27 |

### S5 — Compatibility, sharing, and operational completeness

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S5-01 OpenSubsonic adapter | S3 exit, S4 exit | Supported client/version matrix; credential mechanism, browsing/search, canonical/alias mapping, range/raw/transcode, cover delivery, favorites/playlists/scrobble; protocol translation only at boundary. Verify real clients. | A30, A33–A34, A39–A40, A47–A48; V07, V12–V14 |
| S5-02 Jellyfin adapter | S3 exit, S4 exit | Document supported subset, actual clients and auth; canonical state through adapter occurrences, browse/stream/artwork/favorites/playlists/listening where supported. Do not claim full Jellyfin server parity. | A30, A33–A34, A39–A40, A47–A48; V07, V12–V14 |
| S5-03 Public sharing | S3 exit, S4 exit | Validate separate browser surface ownership, link scope/snapshot vs live semantics, revocation/expiry, private metadata/cache isolation, rate limits, narrow grant without account or unrestricted Catalog access. No embedded API UI. | A35, A45, A49, A77; V13, V15 |
| S5-04 Notifications and operations | S2-05/07, S3 exit | In-app, SMTP and Telegram are Core; Webhooks backlog. Durable internal effects, bounded retry/dedupe/rate controls, role subscriptions, authorized real delivery test; configuration revisions, secrets, health, metrics, diagnostics/Doctor, support docs. | A41–A45, A51, A75, A77; V16, V19–V20 |
| S5-05 Deployment, retention and recovery | S2 exit, S3 exit, S4 exit, S5-01–04 | Independent containers, documented mounts/arch/least privilege, secret handling, CI/dependency/SBOM and upgrade preflight; recover consistent DB+media+protected auth+sole-copy pending work and retained reporting history onto clean infrastructure; retention and session rollback policy. | A30, A35, A45–A46, A51–A52, A54, A74–A78; V17, V20, V26 |

**S5 exit:** required native/compatibility playback, public sharing, charts/statistics/scrobbling, Admin+CLI operational controls, in-app/SMTP/Telegram, independently deployable applications and rehearsed restore/upgrade. Check supported external credentials and actual supported clients. No Webhook implementation required. Unselected legacy functionality remains backlog.

### S6 — Qualification and controlled production cutover

This stage separates **development/qualification work** from **operations requiring the owner**. Agents may produce tested migration tooling, synthetic rehearsals, plans and evidence independently within the authorized sandbox. Real source access, real historical-state apply, production upgrades, live credentials, publication/deployment and cutover require specific operator authorization. Do not delete historical media as part of this stage.

| Packet | Predecessors | Work / observable exit | Acceptance targets; gates |
|---|---|---|---|
| S6-01 600K qualification | S2/S3/S4/S5 exits | Isolated representative 600K scale and soak; varied tracks, credits, histories, duplicates, mounts and contention; DB/index/TOAST, memory, CPU, I/O, TTP/TTS, cache and report/privacy performance, failure injection and recovery. Compare to declared budgets; fix regressions. | A50–A51, A54, A79; V01, V05, V11–V13, V16, V20, V23–V27 |
| S6-02 Migration tooling/rehearsal | S5 exit | Read-only legacy discovery and input manifest, capacity plan, canonical ID mappings, pending listener-state reports, incremental restore, final delta/freeze rehearsal; verify source unchanged. Synthetic rehearsal first; private data only in explicitly authorized protected environment. | A22–A23, A52–A53, A72, A78; V08, V17, V21 |
| S6-03 Release candidate evidence | S6-01/02 | Full 116-requirement/79-scenario evidence reconciliation; verify all 27 gate criteria against their due scope. Close all pre-migration release-blocking gates; identify any final real-source/delta/cutover evidence still due in S6-04/05. Record actual dependency/licenses/platform matrix, independent security and restoration proof, operator runbooks and proposed support limits. | All A01–A79; V01–V27 |
| S6-04 Authorized historical ingest and state apply | S6-03 + explicit owner authorization | Read-only processing of original collection using capacity and custody plan; reconcile exported state incrementally, preserve C# database/source, quantify unresolved/candidate duplicates and verify actual data. No destructive cleanup. | A22–A23, A50, A52–A53, A72, A78–A79; V08, V17, V21 |
| S6-05 Authorized final cutover | S6-04 + separate explicit owner approval | Final delta/write freeze, four-user and real-client validation, verified backups, recovery of post-cutover writes, versioned deployment and health checks, final acceptance/gate reconciliation and sign-off. Before switching traffic, all release-blocking gates applicable to switching must have passed; post-switch health evidence completes cutover. No historical deletion. | A35–A39, A46–A49, A52–A54, A79; V17, V20–V21, V27 |

**S6 exit:** baseline's Core/cutover functionality demonstrated on intended workload; all release-blocking validation closed; source and listener-state preservation proved; no unresolved consequential defect. Document deferred non-Core backlog and supported scope. Real-media reclamation beyond normal explicitly authorized policies is a separate later action. Never treat “green CI” or “S0–S5 implemented” as migration approval.

## 5. How to work with other agents and CI

The repository-local process is designed for a single coding agent to plan, implement and self-review ordinary packets, or for an Architect → Developer → Reviewer handoff when independent agents are available. For security, identity correction, persistence invariants, storage failure semantics, and production qualification, independent review is especially valuable and mandatory wherever the governing gate requires it. The architect uses the existing contract, identifies exact scope and tests; the developer implements; the reviewer reads the code and reruns decisive tests, not the implementation agent's summary. Findings return to the developer for remediation. Do not require the owner to relay every prompt between roles. If the runtime has no independent reviewer, record the actual review type and arrange required review through the owner's normal workflow before the relevant gate closes.

Prepare scoped, coherent packet changes with evidence and hand them to the repository server; do not create commits yourself. Keep private data and volatile generated files out of Git. Never commit secrets even temporarily. Hosted CI cannot be claimed until actual results are observed; local CI-equivalent tests are a different evidence class. If the agent is not authorized to push, hosted-run qualification may remain pending while independent local work proceeds. The package's original checksum manifest described delivered documents; if the repository intentionally maintains an updated manifest, follow the existing documented scope and regenerate/review it after approved document additions without overwriting locally modified baseline files. Record the original baseline tag/checksum separately from mutable execution status. Do not make source changes merely to force an outdated manifest to agree.

## 6. Reusable agent continuation prompt

Use this same prompt at the beginning of any session. It replaces the one-time S0-01 assignment; it is intentionally not a command to rewrite or implement every feature in one oversized diff. The owner can narrow the scope or authorize specific external operations in the session instruction. Local implementation and disposable development tests are in scope; creating Git commits is not.

```text
Continue implementation of the new Melodee ecosystem from the current working
state in ~/src/melodee-project/melodee/api. Treat design baseline 0.2.0 as
normative. Read AGENTS.md, design/EXECUTION-GUIDE.md,
design/IMPLEMENTATION-STATUS.md, the accepted decisions, and the relevant
specification, acceptance and validation sections for the next packet.

Operate autonomously within the accepted design. Inspect the actual repository,
existing changes, tests and evidence; do not overwrite user work or trust a
reported completion without checking. Establish the next eligible packet from
the register. Plan it, implement it, run targeted verification, review the diff,
record real evidence and update the execution status and validation register.
Then continue directly into the next eligible packet. Do not stop after every
packet or ask me for routine next-step instructions. At a stage exit, verify the
actual stage criteria before progressing to dependent work. A blocked dependency
blocks dependent work; continue other eligible work when safe.

For this launch, I authorize local implementation and disposable development
tests in melodee-api. Prepare the checked change for the repository-server
commit workflow; do not create Git commits yourself, and do not push, publish,
release, deploy, change production or legacy systems, destroy media, access
private exports or use paid/external services without separate authorization.
Do not modify sibling repositories unless I expressly expand the scope. Never store
binary objects in any database. Keep the API headless; use Artist, Release and
Track consistently. Preserve canonical identities and user state, prevent
duplicates before conversion, capture reporting facts from inception, and keep
ordinary unit tests fast. Telegram is Core; Webhooks are backlog.

Make evidence-based implementation decisions without requesting approval for
ordinary choices. A settled design change, unapproved license, consequential
security/data-loss risk, unsupported external resource, or operational approval
boundary must be recorded and escalated; do not silently bypass it. Respect
independent security review and actual real-client/scale gates. Keep proposed
budgets distinct from measured evidence. Do not claim an unavailable test passed.

Continue as far as safely possible within this session. If the session ends or
an actual blocker prevents progress, checkpoint the repository and status file
with an exact resume step, what was verified, and what remains. Do not claim
background work or production readiness. Begin by verifying reported S0-01
and completing S0-02, unless the actual status register shows later verified work.
```

For subsequent sessions, the register and real tree determine the next packet, not the last line of this prompt. Commit handling is defined by the root `AGENTS.md`: the repository server creates commits and the agent only hands over the checked change. When ready to involve `melodee-cli`, auth UI, Admin UI or retained clients, expand the allowed sibling scope explicitly once; do not need separate permission for each normal feature in that approved scope. To authorize all four new repositories from the outset, replace the sibling-scope sentence with: “I also authorize local development in the three new sibling repositories, `melodee-cli`, `melodee-auth-ui` and `melodee-admin-ui`, when the relevant packet becomes eligible. Do not change the retained consumer or legacy repositories without authorization.” The agent must not invent missing working paths or clone private repos without access. A guide installed in Git is not an automation daemon; it only governs future active sessions.

## 7. Installation and maintenance of this guide

Add `design/EXECUTION-GUIDE.md` and `design/IMPLEMENTATION-STATUS.md` without replacing existing baseline files or code. Initialize the ledger only once. On future updates, merge with existing progress rather than resetting it. Insert this short instruction into the existing root `AGENTS.md` (once). The
root `AGENTS.md` completion and commit policy takes precedence over examples in
this guide.

```markdown
## Continuous implementation

For implementation work, read [the execution guide](design/EXECUTION-GUIDE.md)
and [implementation status](design/IMPLEMENTATION-STATUS.md). Use the accepted
baseline, select eligible packets by dependency, implement and verify, update
persistent evidence/status, then continue without requesting routine next-step
approval. Respect current user authorization, hard safety/architecture gates,
and explicit operational approval boundaries. Do not reset the progress ledger.
```

Cross-link from `design/START-HERE.md` and `design/IMPLEMENTATION.md` if those files still point new contributors only to the one-time bootstrap assignment. Preserve their substantive accepted content. If the current repository has already implemented more than the seeded report, reconcile the ledger with actual evidence; do not regress to S0-01. Keep design 0.2.0 as the governing version; this is an additive execution supplement, not a new product design version or server version. Update document checksums using the existing verified procedure only if maintained by the repository.
