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
- OpenAPI authority remains `1.19.0`, 317 paths / 385 operations / 214
  administrative operations / 523 schemas, SHA-256
  `f5b4cdde7f76b514bf6123f7b1f19502c2855d068d23b640a227f38c28d8bc95`.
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
| T05 | PARTIAL | artist alias, release alias, band-member relationship, equal-title and studio/live ambiguity, conflicting release-group IDs, confirm/reject and auto-link withholding now asserted; regional-edition cases open |
| T06 | PASS | merge/split, redirect cleanup, preference preservation and durable rejected-candidate behavior |
| T07 | PASS | byte-exact `expected-missing.csv` and minimum-two case |
| T08 | PASS | three requirements, three occurrences and three edition IDs exposed for the merged reference |
| T09 | PASS | exact `expected-acclaim.csv` row/rank/score comparison |
| T10 | PASS | selected 200.000000 vs global 300.000000; tied tenth/eleventh boundary and optional extension asserted |
| T11 | PARTIAL | 37-card expansion from 9, unique Curation cards and canonical Release rank now asserted; 0/1/10 and unranked/tiered/tied/tracking-only/historical matrices open |
| T12 | PASS | live watched synthetic drop → ingest → reconcile, fulfilment and reversal |
| T13 | PASS | synchronous merge repointing and coalesced reconcile job |
| T14 | PARTIAL | 87/100 with 10 Ignored now asserted (actual 87.0%, adjusted 96.7%, zero-eligible null); explicit unavailable/unresolved/ambiguous variants open |
| T15 | PASS | 48 Playwright tests, 200% reflow, keyboard tabs, artwork fallback, denial and conflict; 219 overflow checks; 146 axe combinations |
| T16 | PARTIAL | edition-pinned paging across activation and active-edition export asserted; expired snapshot/credential-retry and unauthorized-facet cases open |
| T17 | PASS | behavioral admin-operation authorization and Curation read/write test |
| T18 | PASS | blocked destination, localhost mixed-address resolution, redirect loop/cross-host revalidation, credential URL, slow-origin timeout, inert script bytes, spreadsheet import formulas and CSV export formula neutralization |
| T19 | PARTIAL | parallel edit/stale 409 and URL-import cancellation asserted; lost-reply replay and build-failure prior-version matrix open |
| T20 | PARTIAL | scale workload and local dump/restore executed; details/cards/selected now meet targets; global and missing still miss; external mode, rebuild and ingest burst open |
| T21 | PASS | combined-entry split preserves parent rank |
| T22 | PASS | top-global and missing-filtered Acclaim cohorts |
| T23 | PASS | scheduled refresh draft and trusted refresh notification |
| T24 | PASS | overlap intersection/union, planner, saved views, daily progress snapshot and retained fulfillment cause |
| T25 | PASS | portable, combined split, policy round-trip and post-merge reference split with redirect cleanup |

T20 measured p50/p95 (100 warm samples each, debug in-process API, disposable
PostgreSQL 18.3): global Acclaim 5491.907/5717.363 ms (target ≤300 ms, missed),
consolidated missing 1985.575/2046.588 ms (target ≤500 ms, missed), Curation
detail 2.262/2.804 ms, 37-card Release 4.786/12.505 ms, selected 20 Curations
976.202/1009.687 ms (p95 marginally over 1,000 ms). The test backed up the
populated database and restored 550,000 synthetic Tracks. Full details and plans:
[`scale-benchmark.md`](scale-benchmark.md).

## 5. Honest residual gaps

- S9 is not fully verified. The partial T04/T05/T06/T08/T10/T11/T14/T16/T18/T19/
  T24/T25 items above require the remaining fixture, UI and edge-case journeys.
- T20 performance targets for global Acclaim (555.709 ms p95 vs 300 ms) and
  consolidated missing (2088.094 ms p95 vs 500 ms) are still missed. The global
  route now limits its page and counts separately, reducing p95 from about 6.0 s,
  but the count/filter query still costs about 0.5 s; the missing report
  aggregates 500,000 observations on demand. The explicit disposition is not
  production-qualified for those routes until the missing aggregate is maintained
  or materialized and the global count path is further optimized. Selected-20,
  detail and cards now meet their targets.
- T20 does not cover the bundled-container/external PostgreSQL deployment modes,
  a derived-data rebuild, or the background ingest burst required by the plan.
- The full `make check` passes at commit `0b4c923` (API, Admin UI, Auth UI, CLI;
  API 41 checks, CLI 18 checks, Admin UI 48 Playwright tests, 313 unit tests).
  Passing gates do not close the explicit S9 items or the T20 performance and
  deployment gaps.

No push, tag, release or production deployment was performed. This report is
evidence for review, not a release authorization.
