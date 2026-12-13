# Start development — Melodee 0.2.0

**Status:** Historical S0 bootstrap work sequence within the accepted design. The consolidated `melodee-project/melodee` repository now contains the implemented Rust API, Admin UI, Auth UI and CLI; this file still defines the original S0 packet scope and is not a current implementation claim. See [implementation](IMPLEMENTATION.md) for S0–S6, the [implementation status](IMPLEMENTATION-STATUS.md) for the current candidate, and [validation](VALIDATION.md) for evidence required to close a gate.

> **Working on implementation now?** The one-time bootstrap assignment in §3.1 is historical. Resumable delivery instructions live in [the execution guide](EXECUTION-GUIDE.md) and the mutable [implementation status](IMPLEMENTATION-STATUS.md): inspect the tree, select the next eligible packet, implement, verify, record and continue. This file still defines the original S0 packet scope.

## 1. Establish the repository boundary (historical)

Create `melodee-api` as the authoritative home of ecosystem-wide design. Copy the contents of the packaged root into the repository root, including `AGENTS.md`, `design/`, `docs/`, and changelog/version information. Review before committing. Keep the original C# system and database untouched, preserve `melodee-rs` as a reference, and keep all private historical exports outside source control. The design version is not a server/API release version; server versioning is established independently.

The other new repositories are `melodee-cli`, `melodee-auth-ui`, and `melodee-admin-ui`. The existing `melodee-android-app` and `meloamp` are retained and adapted. Do not generate their implementations in the first work packet. No UI build is required to compile the API. Do not turn each backend crate into a deployed service. Do not presume permission to create GitHub repositories, publish images, modify production or erase media.

## 2. Read and prioritize

Read [decisions](DECISIONS.md), [glossary](GLOSSARY.md), [PRD](PRD.md), [SPEC](SPEC.md), [implementation](IMPLEMENTATION.md), [acceptance](ACCEPTANCE.md), and [validation](VALIDATION.md), then the relevant architecture sections. The design decisions govern; examples and candidate versions are not silently promoted into accepted contracts. [Diagrams](MELODEE-DIAGRAMS.md) summarize relationships. The new [MQS](architecture/09-mqs.md) and [Statistics and reporting](architecture/10-statistics-and-reporting.md) specifications are required before persistence or ingestion starts.

## 3. S0 work packets — begin here

Each packet is small enough to be reviewed independently. S0 is about resolving expensive structural risks, not writing the full application. Some spikes can proceed in parallel after boundaries are agreed. When an engineering gate can be closed within accepted decisions, record the evidence and chosen contract instead of repeatedly asking for approval. When a proposed action would alter an accepted decision, stop at that boundary and record alternatives.

| Packet | Deliverable and verification | Key gates |
|---|---|---|
| S0-01 Bootstrap | Minimal Cargo project/workspace with headless boundary, versioned toolchain, license decision or explicit pending blocker, dependency policy, environment sample without secrets, fast `make test` and `make check`, separate test commands, basic CI. Demonstrate clean build and warm fast unit test execution; no live DB or FFmpeg in the unit suite. | V20 |
| S0-02 Identity and relational contracts | Review cardinalities and identifier strategy, Artist alias/credit and reserved Various Artists invariants, Track identity vs membership vs Media Asset, merge/redirect and conflict rules, constraints and expected queries. Produce proposed normalized migrations/design and storage accounting method; verify no binary object mechanisms. | V01–V05 |
| S0-03 Required validation and MQS | Implement or prototype typed pure admission/evidence logic, independent flag registry, Unicode validation, membership position/year handling, candidate quality assessments and deterministic reference policy. Prepare labeled corpus and policy/calibration plan; actual media probing in a separate suite. Do not enable unattended upgrade until V23 closes for the chosen scope. | V22–V24, V01, V12 |
| S0-04 Reporting contract | Establish metric dictionary, source grain, effect IDs, timestamps, operation vs attempt, capture ownership, policy revision and event replay/privacy. Review minimal relational outcome schema and rollup strategy alongside catalog DDL. Use synthetic retry/late-event tests; no actual production data. | V25–V26 |
| S0-05 Storage spike | Prove verified mount identity, safe publication and reference switch, crash recovery, stale-owner fencing, in-flight asset pinning and binary-free DB references. Record supported local and NAS/NFS behavior and explicit limitations. | V04, V11, V12 |
| S0-06 Authentication spike | Prove fixed-client browser authorization flow and credential persistence with established libraries, plus real supported compatibility-client login path; account linking, recovery, CSRF/PKCE, revocation and concurrent refresh. Keep UI independently built. Document security risks and unresolved gates. | V06–V07 |
| S0-07 Job/resource spike | Establish durable logical operation/attempt contract, atomic resource admission, per-type/global limits, lease/fencing and pause/drain behavior; no mandatory external broker. | V16 |

A packet can implement a small spike to validate a contract, but a spike is not production authorization. Label exploratory artifacts and preserve results in `design/` rather than treating an untested draft as a shipping contract. Do not mark all S0 gates closed merely because repository scaffolding compiles.

### 3.1 First coding-agent assignment (ready to copy)

```text
Begin S0-01 of the Melodee greenfield project using design baseline 0.2.0.
Read AGENTS.md, README.md, design/DECISIONS.md, design/PRD.md,
design/SPEC.md, design/IMPLEMENTATION.md, design/VALIDATION.md,
and design/START-HERE.md before editing.

Scope: establish a minimal independently buildable headless Rust API
repository, with reproducible toolchain/dependency selection, fast isolated
unit tests, separate integration/contract/media/scale test entry points,
CI checks, safe config examples and documented development commands.
Do not implement the Catalog, authentication, ingestion, full database
schema, frontend or production deployment in this packet. Do not import
legacy migrations or create speculative crates. No binary objects in any
Melodee database. No production data, credentials or historical exports
in the repository. Use Artist, Release and Track consistently.

Review selected dependency licenses and actual toolchain compatibility;
record concrete versions/evidence and any unresolved license decision.
Create the minimum useful structure, not placeholder feature claims.
Keep engineering documentation under design/ and user guides under docs/.
Report targeted verification commands, results and warm unit-test runtime;
report cold build time separately. Document which S0 gates are still open,
what S0-02 needs, and any blocker. Do not mark the whole project or S0 done.
Do not publish, deploy or alter the existing Melodee repositories.
```

## 4. The S1 proof of architecture

After the relevant S0 gate evidence is sufficient, implement the smallest coherent vertical slice, with the eventual boundaries already present: durable job claim and custody, media inspection, required validation, canonical Artist/Release/Track resolution, MQS compare and verified preferred Media Asset, compact durable outcome/timings, immediate search and authorized direct playback, and one favorite per canonical Track/user. Add membership context without coupling Track identity to Release.

Prove the following with a small synthetic audio fixture corpus before using real historical content:

1. Ingest a canonical original Release with known valid fields; record one input generation and correct counts/timing.
2. Reimport exactly identical bytes; no new Track or audio, no fabricated quality score from provider retries, no inflated committed effect count.
3. Import a confirmed equivalent reissue with better verified source and eligible delta Tracks; preserve canonical metadata and ID, update preferred audio only under approved policy; no redundant conversion.
4. Create a Virtual Release referencing existing Tracks and exclusive Tracks; verify Track positions differ by membership without duplicate favorites or audio.
5. Resolve a featured Artist and find the Track by either Artist; protect real punctuation-containing Artist names and same-name distinct identities.
6. Run concurrent identity creation and preferred-audio updates; simulate crash after file publish and after DB commit; retries cannot duplicate entities or reports.
7. Validate corrupt and incomplete sources; retain source for review, show stable reason, never invent a year, number, title or Artist.
8. Fetch audio before playback and submit accepted playback evidence (or test the declared event contract if qualification remains deferred); no play from prefetch, no duplicate replayed event. Capture scopes and actual playback context.
9. Inspect quality/ingestion summary: component scores, comparable policy version, actual canonical changes, independent membership effects, stage times and precise grain. No diagnostic-log parsing required.

The synthetic seed at [evidence/quality-reporting-fixtures.json](evidence/quality-reporting-fixtures.json) is a set of design vectors, not real media or a completed test suite. Add representative real-media labeled fixtures with appropriate rights and privacy. Validate accepted and rejected merges, not merely count reductions. Preserve the existing 40K corpus for a later measured comparison; the historical collection remains read-only until controlled migration.

## 5. Work-packet definition of done

- State affected requirement, decision and acceptance IDs and relevant gate(s).
- Implement the requested observable behavior, including failure and concurrency cases where relevant. No `TODO` placeholders presented as working features.
- Document normalized data ownership, source capture grain, version/coverage and idempotency where the work has reportable effects; no per-request durable log rows.
- Demonstrate permission enforcement, no binary objects in databases, bounded work and no degradation of accepted identity semantics.
- Run fast targeted unit tests, plus necessary integration/contract/media/security tests for that change; report evidence, environment and any failure honestly. Do not run full scale tests in the normal edit loop.
- Update relevant design/implementation status and user-facing documentation for verified working features. Do not change an accepted requirement without explicit change control.
- Keep open validation gates visible. Scope completion is not project completion. Production readiness requires full S6 evidence and the agreed feature set.

## 6. First scale comparison

Use controlled repeatable 40K input and 600K representative qualification at later slices. Count raw inputs separately from accepted canonical entities, membership and asset counts. Record database table/index/TOAST footprint and WAL separately, TTP/TTS and stage latency, duplicate-heavy vs unique throughput, quality/false-merge evidence, report capture/storage overhead, memory/CPU/I/O, 100/250/500 cover delivery, streaming contention, retry/recovery and retention. Use a declared machine/configuration/corpus/cache state and approved targets. Do not present historical estimates or example timings as measured improvements. The objective is a simpler, faster, correct platform, not merely a smaller count of Artist or Track rows.
