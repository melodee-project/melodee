# Melodee contributor and coding agent instructions

Read [the design baseline](README.md), [decisions](design/DECISIONS.md), the authoritative [ADR policy and complete index](../design/ADR/README.md), the [mandatory ADR template](../design/ADR/0000-template.md), and the relevant architecture document before implementing changes. Name the governing ADRs in the work report for any change that touches a governed area. This component inherits the root ADR policy without weakening it and never keeps its own ADR directory. Preserve the current user's instructions. This file governs implementation and verification of the API component in `api/` of the consolidated `melodee-project/melodee` repository; it does not grant permission to commit, push, publish, deploy, or modify other components or production systems.

**Before any commit or reporting any work as complete, run `python3 scripts/do-prechecks.py` and quote its actual verdict.** Work is not done until the complete, unfiltered gate exits 0 with zero failures and all checks required by the change have passed — see [Definition of done](#definition-of-done--the-pre-commit-gate). A fast or filtered pass is not completion evidence.

## Implementation, verification and qualification

Track three independent dimensions for every packet and stage:

| Dimension | Question | Evidence |
|---|---|---|
| **Implementation** | Does the functionality exist in source, with its contracts and schema? | Code, migrations, interfaces |
| **Automated verification** | Do deterministic tests and the precheck gate prove the implemented behavior? | Unit/integration/contract/database/media suites, `do-prechecks.py` |
| **Real-world qualification** | Has it been proven against the intended real resource (real corpus, NAS, provider, device, client, scale, restore)? | Qualification runs and recorded limits |

A missing real-world resource blocks **qualification**, not implementation or
automated verification. Do not refuse to implement a subsystem because a
production credential, real device, private export or representative corpus is
unavailable. Build deterministic synthetic infrastructure instead (generated
audio, disposable PostgreSQL, temporary volumes, controlled HTTP/SMTP endpoints,
local identity providers), verify against it, and record the remaining
qualification requirement.

Dependencies are also separated:

* an **implementation dependency** is another packet's contract needed to write
  and test the functionality;
* a **qualification dependency** is real-world evidence needed to declare the
  feature production-ready.

Circular implementation dependencies are a design defect to correct. A packet may
be implemented and verified while a later qualification gate stays open. Never
weaken a security, data-preservation or release-blocking requirement to make
this easier; record the outstanding qualification honestly.

## Continuous implementation

For implementation work, read [the execution guide](design/EXECUTION-GUIDE.md)
and [implementation status](design/IMPLEMENTATION-STATUS.md). Use the accepted
baseline and actual repository state, select eligible packets by dependency,
implement and verify, update persistent evidence/status, then continue without
requesting routine next-step approval. Respect current user authorization, hard
safety/architecture gates, and explicit operational approval boundaries. Do not
reset the progress ledger or repeat previously verified work without cause.

For each work packet:

1. Inspect existing changes, dependencies, acceptance criteria, validation gates and previous evidence. Preserve the user's work.
2. Plan and implement the smallest coherent increment that satisfies the packet. Make routine technical decisions independently within the accepted design.
3. Run targeted tests and the packet-specific acceptance and validation checks. Review the implementation, resolve findings, and obtain independent review wherever the governing specification requires it.
4. Update the implementation status, packet evidence, relevant validation entries, the `api/CHANGELOG.md` `Unreleased` section (mandatory, in the same packet, for every contract, endpoint, behaviour or migration change), user documentation and maintained manifest. Preserve accepted normative requirements.
5. Run the complete pre-commit gate in this file against the final candidate. A packet may be treated as `VERIFIED` only after its scoped acceptance criteria, required review, applicable gates and full prechecks pass. A prototype or partial validation does not close a full-system gate.
6. Record the actual verdict and deliver the checked change to the repository server for the authorized commit workflow. Do not create a commit yourself. A passing gate is evidence, not authorization to perform Git or production operations.
7. Select the next eligible packet and continue in the same session when practical. At a genuine blocker, record what remains, its dependencies, and the exact resume action. Work on independent eligible packets if this does not bypass a failed prerequisite or the repository-wide gate. At session limits, leave a truthful resumable checkpoint, not a false completion claim.

The execution guide provides scope and dependency order; this file defines the
mandatory repository quality and completion policy. Where older examples in the
execution guide or launch prompts suggest a fast check is sufficient, or that
agents should create local commits, use the full gate and repository-server
commit convention here instead. Reconcile those examples and the status-register
completion procedure as part of the next authorized documentation update. Do not
change the agreed product architecture to resolve a workflow discrepancy.

## Domain invariants

1. Use **Artist, Release, and Track** consistently in native domain models, APIs, UI, CLI, logs, and documentation. A Track is not necessarily musical. External protocol names are translated at adapters.
2. A Track has a stable canonical identity. Release membership, playlist entry, source observation, audio encoding, and media location are separate concepts.
3. Every published Release has exactly one main Release Artist. Use the reserved **Various Artists** system Artist for confirmed multi-Artist Releases. Unresolved metadata is not proof of a Various Artists Release.
4. Structured featured and other credits refer to actual Artists. Never manufacture an Artist from a combined billing string merely because a tag contains it. Equal normalized names are candidates, not a global uniqueness rule.
5. Favorites, ratings, playlist references, and listening history follow canonical identities. Metadata edits, preferred-media replacement, and accepted reconciliation must preserve them.
6. Virtual Releases reference shared Tracks. Their exclusive Tracks are valid even if no original studio Release is present.
7. Required validation and MQS are independent of Track identity. Do not use score or bitmask magnitude to infer equivalence or authorize deletion. Reconcile metadata and preferred audio separately, preserving locks and canonical state.
8. Do not publish unresolved required fields, invalid audio or fabricated placeholder years/Artist/Track positions. Title limits are 1–1,000 Unicode characters and Track number is 1–5,000 in membership context; apply the validated policies.

## Absolute storage rule

**Never store binary objects in any Melodee database. No exceptions.** This includes audio, images, thumbnails, uploads, attachments, compressed payloads, binary cache data, database large objects, and binary objects encoded into text or JSON. Database columns contain metadata, relationships, semantic scalar values, and references to files. Binary objects are managed through the storage boundary.

Do not add a special-case exemption for authentication, fingerprints, provider payloads, or tests. Resolve serialization and ownership within this constraint. Review migrations both for binary column types and for disguised object payloads. See [ADR-0008](../design/ADR/0008-headless-services-and-storage-boundary.md).

## Architecture and implementation

- Keep the API headless. The Admin UI (`admin-ui/`) and Auth UI (`auth-ui/`) are separately built and deployed applications in this repository. Domain crates do not depend on the application crate.
- Keep PostgreSQL authoritative for structured metadata. Start with normalized relations and justify each derived table, denormalization, retained observation, and index with its purpose and lifecycle.
- Implement duplicate prevention before expensive normalization and publication. Use transactions, coordination, and idempotency to make concurrent retries safe; a process-local cache is insufficient as the only correctness mechanism.
- Do not equate one successful hash/fingerprint/provider match with every form of semantic identity. Preserve evidence and negative/manual decisions at the scope where they are valid.
- Storage Volumes represent physical locations in one Catalog. A missing mount must not cause local fallback writes, Catalog deletion, or inferred media deletion.
- Treat file publication and database commit as separate recoverable steps. Never claim one ACID transaction covers PostgreSQL and multiple filesystems.
- Use mature libraries for cryptography and authentication protocols. Complete the native-client and compatibility authentication gates before declaring security ready.
- Implement every job type with persistent administrative controls and effective resource bounds. Telegram is Core; Webhooks remain backlog.
- Handle Unicode and quotes with structured serializers, parameterized queries, URL construction, and safe UI rendering. Do not destroy titles to hide escaping defects.
- Reporting is part of each work packet: specify grain, event/effect identity, source, unit, time, authorization, retention and verification. Capture real committed outcomes before real ingestion/playback; report attempts separately. Do not count prefetch as a play or duplicate history across retries.
- MQS scores and reports carry version/scope/freshness; missing and stale data are not zero. No unvalidated scoring weights or performance targets are to be presented as proven. Use [MQS](design/architecture/09-mqs.md) and [reporting](design/architecture/10-statistics-and-reporting.md).
- Keep raw credentials and private historical exports out of fixtures, logs, screenshots, design bundles, and source control.

## Scope and change discipline

The retained Android and Meloamp applications are adapted, not rebuilt. Production cutover includes charts, listening statistics, native scrobbling, public sharing, OpenSubsonic, and Jellyfin compatibility. A working native player alone does not complete the project.

Accepted decisions require an explicit recorded change when the user changes direction. Technical validation can revise a candidate library or a detailed mechanism while preserving the accepted behavior. Keep the decision register, requirement, specification, and acceptance case consistent; do not silently weaken a requirement to make a test pass.

Do not inherit the old Rust schema, UI, migrations, or release contract merely to preserve sunk work. Reuse independently useful components only after assessing their behavior and dependencies. Historical source reports are evidence, not implementation instructions.

**API contract compatibility.** [ADR-0016](../design/ADR/0016-ecosystem-versioning.md)
classifies PATCH as a backward-compatible correction, MINOR as a backward-compatible
addition, and MAJOR as a breaking change: removed operations, an incompatible
schema change, or incompatible authentication/authorization semantics. A MAJOR
requires a new URL major (`/api/v2`); never remove or redefine a published
`/api/v1` operation. Re-vendor, regenerate bindings and cite the ADR. Use the
[compatibility guide](docs/contract-compatibility.md) for decisions and evidence.

## Definition of done — the pre-commit gate

`scripts/do-prechecks.py` is the repository's single, authoritative quality gate.
It applies to every implementation packet, bug fix, refactoring, dependency
update, configuration change, test change and documentation change. Run it from
the repository root before any commit and before reporting any work as complete:

```bash
python3 scripts/do-prechecks.py        # equivalent to: make prechecks, if the alias exists
python3 scripts/do-prechecks.py -v     # same full gate, streaming each command's output
```

Progress streams as it works: one line per check (on a terminal the running check
is rewritten in place with elapsed seconds), a heartbeat for long steps, and the
result row the moment each check finishes. Do not treat a still-running gate as a
silent or hung one. Allow the gate to finish, subject to its bounded timeouts; a
streamed `RUN` line is progress, not a verdict.

Commits are created on the repository server, not by the coding agent. The gate
runs in the working copy first and produces the evidence accompanying the change.
It reads the filesystem, so a dirty or uncommitted working tree is expected and
is never itself a failure. Do not require a clean Git index, a commit, a remote
push or a hosted CI run merely to execute the local gate. Preserve the user's
commit convention and authorization boundaries.

### The completion rule

**Work is not complete until the complete, unfiltered gate exits 0 with zero
failed checks, and all checks required by the change have actually passed.** A
failed check, a crashed check, a non-zero exit, an interrupted run, or an omitted
required check blocks completion. Prechecks are necessary but not sufficient:
packet-specific acceptance tests, technical validation, architectural invariants,
and required review must also be satisfied.

The canonical completion invocation is `python3 scripts/do-prechecks.py`.
Output-only options such as `-v`, `--ci`, `--no-color`, `--json` and `--report` are
permitted when they do not reduce coverage. Verify the actual invocation as well
as the exit code, check set and results. Do not equate exit 0 or a JSON `pass`
field alone with completion.

| Verdict or condition | Completion policy |
|---|---|
| Full `RESULT: PASS` with no failures | Eligible only if required checks ran, warnings are assessed, and packet-specific evidence is sufficient. |
| Full `RESULT: PASS (with gaps)` | Eligible only for explicitly identified planned coverage gaps outside the packet's required scope. Never count a skipped check as a pass. |
| `RESULT: FAST PASS`, `--fast`, `--only`, or any filtered run | Iteration evidence only, even if the script prints a regular PASS or exits 0. |
| `--allow-offline`, `--allow-missing-tools`, or any reduced-coverage workaround | Diagnostic evidence only; not a substitute for the full completion gate. |
| Required check missing, skipped, empty, entirely ignored or reported only as a warning | Not verified. Restore meaningful coverage or record a blocker. |
| `RESULT: FAIL`, non-zero exit, timeout, interruption, or invocation failure | Not complete. No commit handoff or `VERIFIED` claim for that candidate. |

Planned suites that genuinely belong to a later packet may remain gaps during
incremental development, provided the current packet does not depend on them.
Identify each gap, its owning packet or validation gate, and why it does not
invalidate the current scope. A previously required suite must not regress to a
planned or optional suite. Missing required tooling is a blocker, even when an
older script reports it as WARN or SKIP. Assess every warning; resolve any that
represents a mandatory requirement or a defect introduced by the change.

### Evidence and final candidate

Run the full gate after all tracked implementation, configuration, test,
documentation, status-register and manifest changes for the candidate have been
prepared. Do not finalize a proposed `VERIFIED` status or hand off the change until
the gate and scoped verification succeed. If the candidate fails, correct any
proposed completion status and record the remaining work or blocker honestly.

Report the actual command, exit code, literal `RESULT:` line (or equivalent
complete JSON verdict), passed/failed/skipped/warning counts, total duration,
all gaps and warnings, and relevant packet-specific test evidence. State the
scope and remaining validation work. Never fabricate an example as evidence.
For illustration only, a successful early-stage report might look like:

```text
Command: python3 scripts/do-prechecks.py
Exit code: 0
21 checks: 17 passed, 0 failed, 4 skipped, 0 warnings   total 2.4s (compile time included)
RESULT: PASS (with gaps) — every executed check passed; 4 check(s) skipped.
Coverage gaps: suite:media, suite:database, suite:security, suite:soak
Scope: illustrative bootstrap-only example; not actual run evidence.
```

Do not summarize a partial run as a full pass, paste only successful checks,
describe a skipped area as working, or infer that an unexecuted test passed.
`--report <path>` can also write a machine-readable record; use a temporary or
ignored evidence path outside tracked source and design files. Preserve the
verdict in the completion message or repository-server handoff. Do not include
credentials, private user data, or unnecessary local environment details in
public evidence. Do not blindly commit raw reports or logs.

A subsequent change to tracked source, tests, configuration, dependencies,
documentation, status or gate code invalidates the previous completion verdict.
Rerun the full gate against the new candidate. To avoid a circular cycle of
editing a tracked evidence file after every final run, keep the final gate's
verbatim output in the external handoff or ignored report. If incorporating a
summary into tracked documentation, do so before the final rerun and quote that
rerun's actual verdict externally. Read-only inspection does not invalidate a
verdict. Unexpected changes caused by a check must be investigated.

### What the gate checks and what it does not prove

The following describes the current Rust gate's intended coverage. Maintain the
actual implementation and documentation together as the repository evolves.

| Check | Evidence and limits |
|---|---|
| `toolchain`, `lockfile` | Pinned compiler and dependency consistency checks; locked resolution must be enforced in build and test commands. |
| `manifest` | Listed files match `MANIFEST.sha256`. A matching hash is not approval of a design change or proof that all relevant files were listed. |
| `docs` | Checked relative Markdown file links resolve; this is not validation of every anchor, diagram or external URL. |
| `hygiene`, `database-rule` | Scans for live `.env`, credential patterns, unexpected binary files and prohibited SQL types. These checks are safeguards, not exhaustive secret detection or proof that no binary objects can enter any database. |
| `python-lint` | Ruff lint of the gate and Python tooling; absence of Ruff currently produces a gap, not a pass. Required tooling must be available for completion. |
| `fmt`, `clippy`, `build` | Formatting, warning-free lint and build for the declared workspace targets and supported feature configurations. |
| `unit`, `doctests`, `suite:*` | Actual test results for the declared suites; required missing or vacuous suites must fail. |
| `deny`, `advisories` | Dependency licence, ban, source and known-advisory policy checks against the resolved dependency graph. |

A green gate does not independently establish Catalog correctness, storage
safety, authentication security, media handling, concurrency correctness,
performance at scale or production readiness. Do not claim guarantees beyond
what the executed checks actually prove. Run the appropriate acceptance and
qualification tests whenever their scope is required by the packet.

### What is not allowed

- Editing, weakening, renaming or deleting a check, test, suite, assertion, fixture, expected result or `deny.toml` entry merely to obtain a pass. Changing the gate or policy is a reviewed change with a recorded reason and regression evidence.
- Removing required coverage, making it optional, masking a failure with an ignore, silently filtering tests, or treating an empty or entirely ignored mandatory suite as successful.
- Using `--fast`, `--only`, `--allow-missing-tools`, `--allow-offline` or a manually selected subset as the completion gate. These may help diagnose problems, but cannot satisfy this Definition of Done.
- Claiming completion when a required tool is absent, the gate cannot run, or an external dependency prevents required verification. Repair the environment or record a blocker.
- Changing dependency resolution, silently refreshing checksums to bless unapproved edits, adding blanket licence exceptions, or altering application behavior solely to silence a legitimate check.
- Staging, committing, pushing, publishing or deploying solely because a gate passes. The repository server performs commits; other external operations require separate authorization.

### When the gate fails

1. Read the failing check's command, output and coverage details. Distinguish implementation defects from environmental or external failures; investigate before assuming flakiness.
2. Fix the root cause within the authorized scope. Compilation, lint, formatting, test, licence, security, database-rule and hygiene failures must not be deferred silently. Use targeted reruns for diagnosis.
3. If the issue is genuinely outside the packet's authority to fix, record the precise blocker, reproducible command, relevant sanitized output, owning gate, and next action under `design/`. Do not mark the packet complete or hand it off for commit. Work on independent tasks only where doing so is safe and does not evade the gate.
4. Rerun the full gate against the final candidate and quote the actual verdict. Do not rely on a previously successful run or a successful rerun of only the failing check.

### Maintain the gate as a living engineering contract

Every packet that introduces a crate, target, feature, migration, generated
contract, script, tool, or test suite must evaluate whether the gate still covers
that change. Update the gate and its tests in the same increment when coverage
would otherwise be incomplete. Do not postpone known coverage regressions.
The following are ongoing maintenance requirements, not a claim that every
enhancement is already implemented in the bootstrap script:

- **Workspace coverage:** discover all Cargo workspace members, not just the root package and `tests/*.rs`. Cover all applicable libraries, binaries, integration tests, doctests and other declared targets, including custom test paths. Explicitly handle intentionally excluded packages and supported feature combinations; no silent omissions.
- **Reproducibility:** use `--workspace` and `--locked` for applicable Cargo commands, including builds, checks, lints and tests. Use workspace-wide formatting, locked dependency metadata/resolution, and dependency-policy checks for the full supported graph. Keep Cargo.lock, the pinned compiler and required helper tool versions reproducible. Do not introduce automatic lockfile updates inside the gate.
- **Suite lifecycle:** maintain an explicit required/planned/qualification suite inventory. When the packet introducing a mandatory suite is verified, promote that suite to required in the appropriate gate; its subsequent disappearance or lack of meaningful tests is a failure. Detect unexpected zero-test results or all-ignored required tests, rather than relying only on the subprocess exit code. Document the required scope of separate qualification suites and enforce their execution when applicable.
- **Gate self-tests:** exercise the Python gate itself with isolated, synthetic inputs and mocked commands where appropriate. Cover success, command failure, missing tools, timeouts, child-process cleanup, required-suite disappearance, empty/ignored tests, partial runs, malformed manifests and JSON/exit-code consistency. Run the gate's own lint and fast self-tests as part of the full gate once introduced. Do not execute production operations as a self-test.
- **Verdict contract:** make human and JSON output unambiguously distinguish full, fast, filtered and reduced-coverage invocations, with effective check selection, failures, warnings, skips and exit code. Do not let `--only` or a JSON `pass` appear to be full completion evidence. Until the script is hardened, follow the invocation and coverage rules above.
- **Database safety:** keep the static SQL check from the first migration. Extend coverage as persistence is introduced to inspect actual migrated PostgreSQL schemas, large-object use and application write paths for prohibited binary payloads, including disguised objects in text or JSON. Check migrations and schema in a disposable database; never run destructive test setup against production. Static scans and schema types alone cannot prove the absolute storage rule. Preserve required binary-storage regression tests and manual review of serialization changes.
- **Repository hygiene:** strengthen secret scanning beyond the current first-8-KiB pattern scan; cover complete relevant text contents, additional credential formats and risky generated/configuration files. Exclude only explicitly justified generated or external trees, use safe bounded scanning, and never print a detected secret. Keep reviewed fixture/asset exceptions narrow; repository binary fixtures do not relax the database prohibition.
- **Bounded execution:** retain streamed progress, bounded subprocess/runtime limits, safe cleanup of subprocess trees on timeout, and actionable errors. Avoid unnecessary recompiles, duplicate broad test invocations and accidental runs against real services. Verify that checks do not modify tracked files. Build outputs and optional reports belong in ignored or temporary paths.

The current script has bootstrap-era limitations (including root-oriented Cargo
selection and verdict ambiguity for filtered/JSON invocations). Treat them as
known limitations to address as relevant work lands, not as proof of already
implemented coverage. Add or repair the relevant check before closing a packet
whose verification depends on it. Document other outstanding hardening in the
implementation status with an owner/packet and due scope. Do not weaken the gate
or delay required verification simply because it is inconvenient.

### Ecosystem and CI alignment

Use the same `python3 scripts/do-prechecks.py` entry point in the other Melodee
repositories when they are implemented or adapted, with technology-appropriate
checks and the same completion, coverage and evidence semantics. Do not copy
Rust-only commands blindly into UI, Android or Electron projects. For a
cross-repository packet, run the full gate in each changed repository plus any
applicable cross-client contract tests. Do not change other components
without the user's authorization.

Use the same gate in GitHub Actions for the ordinary repository checks:

```bash
python3 scripts/do-prechecks.py --ci
```

Provide required tools and isolated dependencies in CI. Keep CI and local gate
semantics aligned rather than maintaining independent, drifting check lists.
Every suite listed in `SUITE_REQUIRED_ENV` in this gate must be executed by the
hosted job that provides `MELODEE_TEST_DATABASE_URL` (the `database` job in
`.github/workflows/api.yml`): without the variable the gate reports the suite as
a coverage gap and still exits 0, so a missing step is not visible in the check
result. `scripts/ci-hardening.py` fails the root gate when a declared suite has no
such step; add the workflow step in the same change as a new database-backed
suite.
Additional platform, packaging, security, compatibility, load and release
qualification jobs may extend coverage; none substitutes for the common gate.
Avoid unnecessarily executing the same ordinary suite twice in a CI job.
Do not claim hosted CI has passed unless the actual hosted result was observed.
Do not push, publish or change remote protection settings to obtain evidence
without authorization.

## Development and verification

Daily unit tests must be fast, deterministic, and isolated from databases,
networks, media conversion processes, large collections, and sleep-based timing.
Separate integration, client-contract, concurrency, media, security, load, and
soak suites. Document actual timing on a reference machine, including whether
compile time is excluded, the cache state and the actual test scope.

Maintain three levels of verification:

| Level | Purpose | Proposed performance target |
|---|---|---|
| Targeted tests and fast unit suite | Inner development loop; use `--fast` or targeted test commands where useful | Seconds for targeted tests; warm unit suite under 30 seconds |
| Full prechecks | Mandatory ordinary completion and pre-commit gate | Warm gate under 60 seconds, subject to measured calibration |
| Qualification suites | Real PostgreSQL/media/NAS, security, compatibility, representative load, scale, recovery and endurance evidence as required | Explicit measured budgets per suite and governing validation gate |

These performance targets are engineering goals pending measurement, not
permission to skip required checks or claims about current performance. If a
required ordinary check exceeds the target, profile and improve it without
reducing meaningful coverage. Keep large or long-running qualification workloads
separately selectable and explicitly required for the appropriate work packets
and release gates; retain bounded regression/smoke coverage in ordinary
prechecks. Do not automatically add every future large test to the routine
commit gate just because it is discoverable, and do not move a mandatory
regression check out of the gate merely to improve timing.

Run verification that addresses the change's concrete risk. After the required
gate passes, continue the work rather than repeatedly running broad suites
without new changes. Never place a 600,000-Track load test inside the default
unit-test command. See [acceptance](design/ACCEPTANCE.md) and
[implementation](design/IMPLEMENTATION.md).

Use `design/` for engineering decisions and plans. Every ADR, including an
API-internal decision that meets the root `AGENTS.md` criteria (architectural
boundaries, contract-affecting or versioning choices, supersessions, direction
changes), is recorded directly in the single flat `../design/ADR/` directory with
the next global identifier and is added to the single index in
`../design/ADR/README.md` in the same change. This component never creates an ADR
subdirectory, never keeps a component index, and never restarts numbering.
Never duplicate or silently renumber a record. Follow
`../design/ADR/0000-template.md` and the policy in
`../design/ADR/README.md`.
Use `docs/` for accurate instructions for working features. Proposed command examples must remain labelled
until implemented and verified.

Maintain `MANIFEST.sha256` according to the repository's existing manifest
scope and documented process. Review intentional document edits and refresh only
the applicable entries before the final gate; investigate unexpected mismatches
rather than blindly regenerating all hashes. Preserve the original released
design baseline identity separately from mutable implementation evidence.
