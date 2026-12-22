# Artwork Manager implementation worklog

## Baseline and working state

- Assigned branch: `sph.2026-12-19.02` (base `43c84a3`, product/API 1.16.0).
- Starting tree: clean at owner checkout `/home/steven/src/melodee-project/melodee`.
- The owner created manual commit `711a92a` on this branch; agent work after
  that commit remains uncommitted. The agent performed no push, merge, tag,
  publication, production access or live-provider spend.
- Governing decisions read: ADR-0008, ADR-0016, ADR-0049, ADR-0054, ADR-0065,
  ADR-0066, ADR-0096, ADR-0097; ADR-0100 added and indexed for this work.
- Round 2 added explicit review-only alternatives (Brave forced review-only,
  transient process-memory candidates/previews, explicit conditional selection),
  independent multi-select Artist gallery replacement by image id/revision and
  per-target purpose overrides. Round 3 added bounded MusicBrainz release and
  artist identity resolution (migration 0111, proposed expiring evidence,
  independent corroboration, no accepted-ID writes), read-only identity evidence
  in the owner panel and the additive admin/CLI operation. Contract surface is
  now 267 paths / 328 operations / 159 administrative / 444 schemas with SHA-256
  `aeecdab2650ab1672c5cc7f73f340b6e49ae7a06e6456e46db0b040d93b9440a`.
- Unrelated concurrent uncommitted edits were observed in the source tree
  during this session (`api/src/ingest/source.rs`,
  `shared/melodee-metadata/src/parsers/nfo.rs`,
  `shared/melodee-metadata/tests/supplied_corpus.rs` and
  `design/test-sidecar-files/*`). Their intended content was preserved. One
  newly added NFO test probed the `/proc/self/fd/...` path via its filename
  rather than file content, so both tracks were read as track 2; the test probe
  was corrected to identify its distinct fixture bytes and a Clippy
  `too_many_lines` allow was added. With that correction the concurrent NFO test
  and the full API gate pass. This test-only repair is recorded here because it
  is outside the artwork feature.

## Phase progress

| Phase | Outcome | Evidence/status |
|---|---|---|
| 0 | Baseline traced against the actual Rust paths, existing owner artwork storage, ingestion, job/scheduler, provider and Admin UI boundaries | Source inspection complete; worklog captures the material findings |
| 1 | Local classification, purpose-aware publication, conditional primary/additional replacement, locks, cancellation, ART-09 recovery before audio effects | Implemented; classification/provider unit tests and `artwork_manager` integration tests pass |
| 2 | Durable single-target/Release cover workflow through worker + real Cover Art Archive adapter | Implemented; controlled CAA fixture test publishes with provenance and three derivatives |
| 3 | fanart.tv/TheAudioDB/Wikimedia adapters, ordered provider fallthrough, provider configuration/status, shared budget counters and negative cache | Adapters/configuration/counters implemented; CAA and Brave have controlled fixtures. Bounded no-ID MusicBrainz resolution is implemented with release/artist fixtures and proposed-expiring evidence |
| 4 | Individual replacement reasons, visual fingerprints, durable incorrect-image exclusions, restore and lock safety | Implemented in API/worker/UI; concurrency conditions covered by conditional-publication test; dedicated re-encode exclusion integration test remains |
| 5 | Cross-page selection, server-side missing filter/totals and all-missing discography work | Implemented in API/UI; panel tests pass; 61-Release pagination/filter browser scenario passes |
| 6 | Idempotent local-time nightly schedule, preview, run-now handler, per-date guard, resumable cursors, last-run UI | Implemented; nightly guard test passes; pause/cancel/UI/browser and scale benchmark remain |
| 7 | Review-only Brave workflow and multi-select Artist gallery replacement | Delivered in source and UI: Brave is forced to review-only, explicit review searches return transient server-previewed candidates held in process memory for 30 minutes, explicit selection revalidates and publishes conditionally; additional Artist gallery images have independent multi-select replacement by image id/revision. Fixture/unit proof and browser E2E pass; live Brave qualification remains open. |

## Independent audit (round 4)

Two independent review axes were run over the uncommitted diff: repository
standards and the Artwork Manager spec. Fixed in this round:

- Local classification no longer globally excludes ordinary release names
  (`Spectrum`, `Frequency`, `Tracks`), does not guess Artist ownership from
  broad substrings (`Bandicoot`, `band live`) or bare numbered directory files,
  and still excludes explicit Tau/analysis and provenance contexts.
- System-Artist compilations recover the Release cover without attaching guessed
  Artist imagery.
- Legacy automatic cover imports use conditional publication, so a manual upload
  during the race wins instead of being overwritten.
- Provider candidate downloads require JPEG/PNG media types and reject a
  mislabeled WebP/GIF body.
- `poor_quality` replacement requires the same visual composition.
- Failed targets return to the durable queue with a next-attempt time for up to
  three attempts; intermediate retries do not count as committed failures.
- Only providers that returned a conclusive no-match populate the negative cache;
  explicit manual searches bypass the negative cache.
- The Admin UI uses the authoritative `current=primary` read for replacement and
  inspection instead of a first-page inventory guess.
- Stale CLI contract counts were corrected and the new artwork CLI commands moved
  to the `Added` changelog section.
- Ingest queues bounded missing-owner search work after local recovery and after
  a committed Release when an automatic image provider is ready, coalesced
  against active fill targets. This exposed and fixed a latent
  `job_resource`/`job_resource_requirement` table mismatch in the shared job
  enqueue path.
- Reworked review-only alternatives so the HTTP API only queues a durable
  `artwork_search` review job and polls its status; provider calls, candidate
  downloads and validation now occur in the worker. The POST returns `202` with
  a request id, the polling endpoint returns transient candidates, and the Admin
  UI/CLI poll the request. The worker-side path is covered by a fixture test.

- Added configurable per-purpose/origin quality floors for local recovery and
  remote Release cover, Artist portrait and Artist logo searches through typed
  environment settings, with parsing/default tests.
- Bounded ART-09 recovery to the discovered Release root and conventional
  artwork subdirectories, skipped unrelated nested Release directories, and
  included direct children of approved cover roots. Covered by integration
  tests.
- Added transient review-request expiry/purge and provider request/spend cap
  tests.
- Final independent audit added: missing-artwork report predicates now require
  a purpose-appropriate primary, failed targets schedule durable follow-up jobs
  at their retry time, unknown `Card 01/02` names remain unresolved, and owner
  artwork inventory/detail now expose provider provenance for current and
  retired revisions with Admin UI display. Local recovery now prefers
  conventional front names and natural numeric order for primary selection.

The nightly preview now reports eligible/locked/already-pending/deferred totals.

Artwork search submission now supports optional `Idempotency-Key` replay
protection, with Admin UI and CLI key wiring.

Provider candidate downloads consume the shared request budget, numeric
Retry-After delays are preserved, and publication verifies the worker attempt
lease and current identity evidence under the owner lock. ART-09 recovery
extracts a bounded embedded front before an early audio exit. Post-fix independent audit fixed review owner/purpose pairing, purpose-specific
ART-09 missing checks, embedded-front local floors and retained-WebP restore.
Final post-fix audit fixes: manual replacement triggers bypass negative cache;
Artist logos always publish as additional artwork; the owner panel no longer
falls back to an additional row when the authoritative primary is empty; local
recovery approves artwork directories by whole-word markers; and documentation
counts/exclusion wording were corrected. The final audit added and fixes were
applied for: test-suite gate/CI inventory, ADR verification evidence, cached and
accepted identity-evidence publication matching, Artist logo fills alongside a
portrait primary, whole-word classifier directory ownership, and automatic
additional-artwork lock enforcement. The final independent audit then found and
we fixed: exclusion read/write failures, runtime cancellation terminalizing
nightly batches, dropped cross-batch targets, the replacement reason default,
and cached identity in artist/review search. Most final audit findings are addressed, including shared provider
circuit/credential safety, claim-level lookup serialization, accepted-id
precedence, ART-09 conflict vetoes, the separate primary scan budget,
evidence-key-aware nightly cache filtering, retry-clock correctness, cancellation
resume, Wikimedia licensing, bulk idempotency, replacement warnings, stronger
poor-quality improvement/review, active-nightly-batch overlap prevention,
match-decision rejection filtering, legacy visual-fingerprint backfill,
system-Artist artwork exclusion, per-target retry clocks, Run-now nightly
semantics, media-type sniffing, the single-owner manual-upload warning, stale
bulk-target receipts, the provider spending cap, final9 image/classification/
root/race fixes, the shared-page primary selection, the final10 accepted-
Artist-MBID conflict/name-aware scan fixes, source-MBID corroboration, Release
Group fallback, resolver-enabled nightly cache filtering, the Artist coalescing
delay, shared-page action parity, quick-restart target recovery, transient
local outcomes, bounded classifier names and title-collision ambiguity, plus
thumbnail non-retention, current-storage readability reporting, cached-group
edition guarding, idempotent replay re-enqueue, truthful release/candidate
contract records, accepted-ID conflict withholding, post-commit extras
hardening, nightly-preview cache accounting, configured provider order,
interactive job priority, nightly cursor reset, terminal-retry cleanup,
UI refresh/per-target receipts, resolver-outage deferral and accepted-ID
provider continuity, transient local recovery retry, measured detail
improvement for poor-quality replacements, durable per-provider attempt history,
cached-evidence continuity during resolver outages, preferred-size candidate
ranking and per-worker-process per-provider concurrency. MusicBrainz request spacing,
release-group edition guarding and ART-09 accepted-ID/alias lookup are
implemented. Source-provided MusicBrainz ids are preserved as proposed evidence
and never written as accepted ids. Legacy additional rows now remain `unknown`
and artwork search permits a second worker for interactive capacity. Qualification
gaps: live-provider coverage. The Admin UI Playwright E2E suite was run manually:
45 passed, 7 dynamic-playlist tests skipped, including the dedicated 61-Release
Artist pagination/filter scenario, after the mock API was extended with the
artist artwork-summary endpoint and scale fixture. The ordinary gate still skips
E2E by design. The 140 supplied inbound
classification cases now run as an executable acceptance harness. Directory
scenarios S01-S12 and S14-S15 (14 of 15) also execute against recovery; S13 is
covered by the dedicated `changing_file_between_scan_and_read_is_rejected` unit
test, which replaces a discovered file before the read and verifies rejection
while an unchanged sibling still prepares. The 61-Release all-missing backend selection and
browser pagination/filter scenario are covered. All 16 audio-outcome artwork scenarios now have executable coverage:
R01/R02/R05/R16 through the corrupt-audio ART-09 handler/replay test, R03/R04
through the duplicate/inferior-audio recovery test, R06 through open-review
preservation, R07/R08/R10-R15 through the targeted owner/current/lock tests and
R09 through the system-Artist compilation test. The manual 50k-Artist / 100k-Release
benchmark (`artwork_benchmark_fifty_thousand_artists_and_one_hundred_thousand_releases`)
records nightly preview 716 ms, nightly target selection 38 ms, peak RSS, DB
queue depth, cursor resume, a concurrent-ingestion run, `EXPLAIN (ANALYZE,
BUFFERS)` plans for the preview and baseline owner scans, zero provider
requests, and a 100k-Release
all-missing selection 342 ms in a disposable database (5.4 s total including seeding).

## Requirement and acceptance matrix

| Requirement | Status | Evidence / gap |
|---|---|---|
| ART-01 import evaluates local images independently of audio, preserves additional imagery, queues work | Implemented | Local recovery and ingest-triggered search dispatch are tested: existing and newly committed owners queue missing primaries after local recovery when an automatic provider is ready, with active-target coalescing and no network wait |
| ART-02 find one empty slot with durable status | Implemented | `artwork_search` queues, worker execution, Admin UI owner panel; review search is now queued and polled |
| ART-03 flag/replace with expected target and reason | Implemented | Conditional publication, reason target, lock/cancel checks, manual-wins test; legacy automatic cover imports now also use conditional publication |
| ART-04 select covers across pages with confirmation | Implemented | Cross-page selection state, server preview, selected batch; 61-Release browser case covered |
| ART-05 fill complete discography server-side | Implemented | `/artists/{id}/artwork-summary`, `artist_missing` batch, `artwork=missing` filtered page; zero-count disables UI |
| ART-06 nightly missing artwork with preview/run/pause/resume/cancel/results | Mostly implemented | Schedule seed/tick regression, nightly handler once-per-date test, preview/run-now UI; full pause/DST/overlap/budget qualification pending |
| ART-07 inspect/reverse change | Implemented | Revision list + restore endpoint/UI; restore after derivative pruning covered by the API upload/prune test |
| ART-08 reviewed alternatives | Implemented | Explicit review-only alternatives search, server preview, transient in-memory candidates, explicit selection with identity/exclusion/revision/lock revalidation; Brave automatic mode is rejected; controlled Brave adapter fixture passes |
| ART-09 recover local artwork with zero accepted Tracks | Implemented | Real ingest handler corrupt-audio integration test: artist portrait, release front, logo/booklet additional, zero Tracks/new entities, no receipt, retry idempotent |
| A local ownership | Partial evidence | Classifier tests cover cover/band/logo/technical; new-owner three-purpose browser/targeted test remains |
| B publication safety | Partial evidence | Conditional fill/manual-wins/lock/cancel and additional-only replacement tests; barrier race with 30 gallery rows remains |
| C provider order | Partial evidence | Provider config/mode tests, CAA fixture, disabled-provider nightly outcome; multi-provider call-count fixture remains |
| D recovery | Partial evidence | Fingerprint/exclusion code and publish tests; exhaustive-miss/restore-after-prune fixture remains |
| E bulk scope | Implemented and browser-covered | Server filter/summary and selection; 61-Release pagination/filter browser scenario passes |
| F nightly safety | Partial evidence | Once-per-local-date handler test; restart/pause/DST/budget qualification pending |
| G scale | Partial | 50k Artists / 100k Releases benchmark metrics: preview 716 ms, nightly targets 38 ms, all-missing 342 ms, queue depth, resume, concurrent ingestion, EXPLAIN plans and peak RSS (manual ignored test); baseline comparison pending |
| H review/privacy | Partial evidence | Admin capability/scope mapping, secret redaction, provider config tests, controlled Brave adapter fixture, identity endpoint unauthorized test, worker-only review execution/polling fixture, transient expiry/purge and provider budget-cap tests; manual Admin UI E2E passes 45/7 skipped, live-provider qualification pending |
| I artwork without accepted audio | Implemented | ART-09 handler test (manual path through same handler used by auto-ingest) |

## Dataset and acceptance coverage

The supplied `Melodee-Inbound-Artwork-Cases.json` was inspected and its 140
individual cases, 15 directory scenarios and 16 audio outcomes were used to
shape the classifier and ART-09 work. All 140 individual cases now run in an
executable acceptance harness with an explicit purpose mapping for the dataset's
finer vocabulary (`photo`, `scan`, `inlay`, `media_side`, `header`). Directory
scenarios S01-S12 and S14-S15 execute against recovery; S13 is covered by the
dedicated `changing_file_between_scan_and_read_is_rejected` unit test and the
transient ingest retry path. All 16 audio-outcome scenarios have executable
coverage. Live-provider qualification remains external.

## Commands run (literal outcomes)

- `make check` — PASS (all four component gates).
  - API: unit 491; `api_v1` 137; database 97 (1 skipped); ingest 59 (1 skipped);
    artwork manager 91 passed, 1 skipped benchmark.
  - Admin UI: 303; CLI 18/18; website prechecks 18/18.
  - An earlier round-43 run hit an unrelated transient Jellyfin playlist-detail
    test failure; the isolated rerun passed and the full gate rerun passed.
- `npm --prefix admin-ui run test:e2e` — 45 passed, 7 skipped.
- `python3 scripts/adr.py check` — PASS.
- `make contracts-generate`, `make contracts-check`, `make versions` — PASS. Website prechecks/full build — PASS with compatible npm (18 mandatory checks).
- Admin UI `do-prechecks.py --skip-e2e` — PASS with one skip (e2e not run), unit 303 passed, source-rules/format/lint/typecheck/build/browser fixture checks passed.
- `cargo clippy --workspace --locked --all-targets -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- Admin UI `npm run typecheck` — passed.
- MusicBrainz resolver tests: release no-ID fixture publishes CAA through the real manager and refuses accepted-ID writes; artist resolution requires two corroborating releases; a single release is refused. The transient identity-evidence endpoint is authorized, exposes proposed evidence/expiry and rejects anonymous access.
- Migrations 0110–0118 apply in the database suite; schema binary/large-object and migration-ledger tests pass.
- Round 4 added classifier cases for ordinary release titles, substring/number ambiguities and technical directories; system-Artist compilation recovery; conditional cover-import/ingest coverage; mislabeled provider content type; durable three-attempt target retry; explicit negative-cache bypass; and authoritative current-primary reads. Round 5 added ingest-triggered missing search dispatch, active-target coalescing and the shared job-resource enqueue fix. Round 6 moved review-provider work into a queued worker job with polling; a fixture proves worker execution and API polling. Round 7 added configurable local/remote per-purpose quality floors. Round 8 bounded local recovery to approved Release/cover roots and rejected unrelated nested Releases. `artwork_manager` has 91 passed and 1 skipped benchmark; `ingest` 59 passed / 1 skipped; `api_v1` has 137 tests.

## Configuration and migration impact

- Migrations `0112`–`0117` add active lookup waiters, shared provider
  throttling and credential blocks, running-lookup serialization and the
  active-nightly guard. Migration `api/migrations/0111_artwork_identity_resolution.sql` adds proposed,
  expiring identity evidence; accepted identifiers remain in the distinct
  artist/release external-identifier tables. The optional `musicbrainz` resolver
  uses the shared request budget and a one-request-per-second slot reservation
  shared across workers.
- Migration `api/migrations/0110_artwork_manager.sql` adds artwork purpose/
  fingerprint, release external identifiers, provenance, exclusions, locks,
  search batches/targets, lookup cache, provider budgets and nightly cursors;
  registers `artwork_search` job/control/schedule kinds.
- Additive API contract: 267 paths / 328 operations / 159 administrative
  operations / 444 schemas, authoritative SHA-256
  `aeecdab2650ab1672c5cc7f73f340b6e49ae7a06e6456e46db0b040d93b9440a`.
- Provider env configuration is documented in `docs/artwork-manager.md` and
  `docs/configuration.md`; providers are disabled by default and credentials are
  redacted.
- Repeated no-match cache entries now escalate to 30 days.
- Post-commit classifier recovery now fills newly committed Release primaries
  from named covers/thumbnail fallbacks; added a valid-audio ingest test.
- Changelogs updated: root `CHANGELOG.md` and `api/CHANGELOG.md` record the
  artwork manager, provider, recovery, review, budget, idempotency and fencing
  additions; `cli/CHANGELOG.md` records the CLI artwork surface and the current
  267-path / 328-operation / 159-administrative contract.

## Remaining work / next concrete action

1. Exercise the S13 interleaved file-change scenario in the directory-scenario
   harness (the transient boundary has dedicated unit tests for changed and
   vanished files; the runner still skips S13). Folder scenarios now run in
   original, reversed and randomized enumeration order, and L133-L140 execute
   against recovery with L131/L132 covered by the boundary unit tests.
2. Finalize scale proof G baseline comparison; query plans, request counts,
   memory, queue depth, resume and concurrent-ingestion metrics are captured.
3. Run live-provider qualification; it requires owner-provided credentials and
   reviewed ground truth.
4. Rerun the independent audit over the completed state after that
   qualification and record the final verdict.
