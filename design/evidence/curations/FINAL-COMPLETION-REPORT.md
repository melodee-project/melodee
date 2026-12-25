# Curations, Acclaim and Accolades — final qualification report

Status: **S1–S8 verified; S9 qualification remains open.** This report is
delivered with explicit residual gaps; it is not a release, publication or
production-qualification authorization.

## 1. Branch and commit summary

- Branch: `feat/curations-acclaim-accolades`.
- Base: `origin/main`. Working tree clean at report time.
- Commits: `7a8a1a7`, `b186dbd`, `c371061`, `ba86376`, `edee179`, `a279394`,
  `cc3d46a`, `af2af0a`, `f69d2fb`, `0392836`, `246ff9d`, `9436db0`, `222ff12`,
  `7850132`, `49455fd`, `1a1c86c`, `e7b17ac`.
- Inventory: 113 changed files against `origin/main` (API domain/store/migrations,
  OpenAPI and generated bindings, CLI, Admin UI and tests, ADRs, docs, website
  generated reference, evidence). No push, tag, release or deployment was made.
- Product/API version remains `1.19.0`.

## 2. Architectural impact and ADRs

- `ADR-0106`–`ADR-0109` are Accepted under the owner's direct implementation
  authorization recorded in the ADR metadata; `amends: []`, `supersedes: []`.
- `python3 scripts/adr.py check` passes (109 ADRs, 109 index entries, 118 legacy
  exception fields); the branch's ADR validation has passed every full gate.
- No `BYTEA`/BLOB/large-object columns: 119 SQL files pass the database rule.
- OpenAPI authority remains `1.19.0`, 319 paths / 387 operations / 216
  administrative operations / 526 schemas, SHA-256
  `08c97358e07bb0fcc9454c84a3a18fe7d60d47b58cf1fd8e57e76ead51404ece`.
  Vendored consumers and generated artifacts match; `make contracts-check`,
  `make versions` and the CLI contract count checks pass.

## 3. Changelogs and documentation

`Unreleased` entries are present in:

- `CHANGELOG.md` — product entries for Curation sources,
  imports, immutable editions, collection/Acclaim reports, Admin UI surfaces and
  membership cards; see the current `Unreleased` block).
- `api/CHANGELOG.md` — additive migrations, Curation administration, Acclaim
  arithmetic, refresh scheduling, jobs, authorization and reviewable imports.
- `cli/CHANGELOG.md` — `melodee admin curation` and `melodee admin reports`
  commands, including `curation-missing`, `acclaim` and planner/view commands.

Documentation added or updated: `docs/curations.md`, `docs/cli.md`,
`docs/configuration.md`, `website/content-manifest.json`,
`website/sidebars.js`, generated website API reference, and the Curation design
evidence under `design/evidence/curations/`.

## 4. Acceptance and benchmark ledger (T01–T25)

Working ledger: [`acceptance-ledger.md`](acceptance-ledger.md). Summary of the
current evidence state:

| Test | State | Evidence / open item |
|---|---|---|
| T01 | PASS | ranked/chronological HTML parser and bounded URL import tests |
| T02 | PASS | CSV/TSV/Markdown/XLSX/JSON parser and staged-invalid-row tests |
| T03 | PASS | portable round-trip, new-edition archive/restore and non-duplicating import |
| T04 | PASS | API pre-tab counts, missing tab, search and sort; UI Top-N, Missing, Acclaim sort, grid, reload, Clear filters and 10-row mock collection |
| T05 | PASS | artist/release aliases, Band-member relationship, equal-title and studio/live ambiguity, conflicting group IDs, regional alias scope, confirm/reject and auto-link withholding |
| T06 | PASS | merge/split, redirect cleanup, preference preservation and durable rejected-candidate behavior |
| T07 | PASS | byte-exact `expected-missing.csv` and minimum-two case |
| T08 | PASS | three requirements, three occurrences and three edition IDs exposed for the merged reference |
| T09 | PASS | exact `expected-acclaim.csv` row/rank/score comparison |
| T10 | PASS | selected 200.000000 vs global 300.000000; tied tenth/eleventh boundary and optional extension asserted |
| T11 | PASS | 0/1/9/10/37 counts, first-nine expansion, unranked/tiered, tied, tracking-only, archived historical access and corrected historical flag |
| T12 | PASS | live watched synthetic drop → ingest → reconcile, fulfilment and reversal |
| T13 | PASS | synchronous merge repointing and coalesced reconcile job |
| T14 | PASS | 87/100 with 10 Ignored (87.0%/96.7%), zero-eligible null, and distinct unavailable/unresolved/ambiguous/partial counts (14.3%/33.3%) |
| T15 | PASS | 48 Playwright tests, 200% reflow, keyboard tabs, artwork fallback, denial and conflict; 219 overflow checks; 146 axe combinations |
| T16 | PASS | edition-pinned paging/export, unknown edition 404, unauthorized 403 and byte-identical `admin_reports` retry |
| T17 | PASS | behavioral admin-operation authorization and Curation read/write test |
| T18 | PASS | blocked destination, localhost mixed-address resolution, redirect loop/cross-host revalidation, credential URL, slow-origin timeout, inert script bytes, spreadsheet import formulas and CSV export formula neutralization |
| T19 | PASS | parallel edit/stale 409, URL-import cancellation, lost-reply activation replay and prior generation survival after a failed rebuild |
| T20 | PASS | 550k workload, local + external PostgreSQL 17, dump/restore, derived rebuild and background ingest burst; all measured route targets met; CSV export streams |
| T21 | PASS | combined-entry split preserves parent rank |
| T22 | PASS | top-global and missing-filtered Acclaim cohorts |
| T23 | PASS | scheduled refresh draft and trusted refresh notification |
| T24 | PASS | overlap intersection/union, planner, saved views, daily progress snapshot and retained fulfillment cause |
| T25 | PASS | portable, combined split, policy round-trip and post-merge reference split with redirect cleanup |

T20 measured p50/p95 (100 warm samples each, debug in-process API, disposable
PostgreSQL 18.3): global Acclaim 213.122/242.114 ms (target ≤300 ms, met),
consolidated missing 50-row first page 375.837/414.380 ms (target ≤500 ms, met),
Curation detail 2.851/3.472 ms, 37-card Release 4.957/10.358 ms, selected 20
Curations 471.677/517.155 ms (target ≤1,000 ms, met). A 12-file background ingest
burst ran during 20 global samples (196.655 ms p95), created 12 tracks and left
the 550,000 scale Tracks unchanged. The test backed up the populated database and
restored 550,000 synthetic Tracks. Full details and plans:
[`scale-benchmark.md`](scale-benchmark.md).

## 5. Honest residual gaps

- All T01–T25 acceptance rows are PASS. The T11, T14, T16 and T19 edge-case
  matrices are covered by the API tests named in the ledger.
- T20's acceptance elements are covered: local and external PostgreSQL 17 modes,
  dump/restore, derived rebuild and the background ingest burst all ran, and every
  measured route target passes. The JSON report without a `limit` still
  materializes its page (the CSV export streams). The upgrade path was exercised
  as forward-only migrations on fresh disposable databases, not as a historical
  pre-1.19 production database upgrade.
- T16's snapshot case uses explicit `editionId` binding rather than an expiring
  cursor: an old edition reads stably and an unknown edition returns 404 instead
  of silently falling back.
- The full `make check` passes at commit `395b542` (API, Admin UI, Auth UI, CLI;
  API 41 checks, CLI 18 checks, Admin UI 48 Playwright tests, 313 unit tests).
- The remaining caveats are environment or scope limitations, not unverified
  acceptance scenarios. No live third-party publisher fetch, real media library,
  production database, pre-1.19 database upgrade or release authorization was
  exercised.

No push, tag, release or production deployment was performed. This report is
evidence for review, not a release authorization.
