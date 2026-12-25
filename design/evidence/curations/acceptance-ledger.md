# Curation acceptance evidence ledger (working)

This is the S9 working ledger, not the final completion report. It records the
tests that currently provide evidence and the remaining gaps. A `PASS` entry
means the named command was run against a disposable PostgreSQL database and
the assertion passed; it does not claim coverage of every UI journey in
`ACCEPTANCE.md`.

Environment: disposable PostgreSQL created by `api/scripts/dev-db.sh`; synthetic
catalog, synthetic fixtures under `design/curations/examples/`, and local mock
HTTP transports only. No production database, NAS or media was touched.

## Executed evidence

| Test | Requirement | Concrete evidence | Current result |
|---|---|---|---|
| T01 | CUR-01/02 | `api/src/curations/html.rs` ranked/chronological tests; `curations::url_import_job_fetches_and_extracts_ranked_html` | PASS (API/store parser and bounded fetch) |
| T02 | CUR-01/11 | `api/src/curations/import.rs` CSV/TSV/Markdown/XLSX tests; `curations::invalid_rows_are_staged_but_cannot_be_published_until_repaired`; `api_v1::curation_xlsx_upload_is_parsed_in_memory_and_published` | PASS (API/store) |
| T03 | CUR-02/12 | `curations::portable_import_publishes_and_reimport_does_not_multiply_scores`; `curations::new_edition_archive_restore_and_portable_export_preserve_history` | PASS (API/store) |
| T04 | CUR-03/05 | API counts/search/rank assertions; `curations.spec.ts` drives Top-N, Missing, Acclaim sort, grid, reload persistence, Clear filters and the 10-row mock collection; rank badge contrast rechecked | PASS (API and Admin UI) |
| T05 | CUR-04 | `curation_candidates_require_confirmation_and_rejections_survive` (confirm/reject and durable rejection), `curation_candidate_reasons_cover_release_alias_and_artist_relationship` (release alias, verified band member), `curation_ambiguous_equal_title_releases_do_not_auto_link`, `curation_live_edition_ambiguity_does_not_auto_link`, `curation_conflicting_release_group_ids_do_not_auto_link` and `curation_regional_release_alias_remains_a_candidate` | PASS |
| T06 | CUR-04/08 | `reference_merge...` (merge, split, redirect, preference), `combined_entry_split...` and `curation_candidates...` (durable rejection hidden from candidate listing, confirm path) | PASS |
| T07 | CUR-05/10 | `api_v1::curation_examples_match_expected_reports_and_wanted_cards` compares the full CSV byte-for-byte to `examples/expected-missing.csv`, including quoting/Unicode/blank year; minimum-two returns three rows | PASS (API; UI/CLI parity not yet captured) |
| T08 | CUR-05/09 | Fixture `Paper Satellites` has three distinct Curation requirements after declared alternate-title merges; missing JSON now asserts `curationCount` 3, `occurrences` 3 and three `editionIds` (the exact CSV remains 4-column) | PASS |
| T09 | CUR-06 | `acclaim.rs` expected-score test; `curation_examples...` compares every ranked row to `examples/expected-acclaim.csv` and asserts six-place/display forms | PASS (API/store) |
| T10 | CUR-06/10 | `curation_examples...` asserts selected 200.000000/global 300.000000; `api_v1::acclaim_boundary_ties_include_the_tied_tenth_and_eleventh_scores` asserts the tenth/eleventh tied score, stable competition rank 10, default limit truncation and optional boundary extension | PASS |
| T11 | CUR-07 | `curation_examples...` asserts four cards, three scored memberships/first places and 300.00; `api_v1::release_curation_cards_expand_from_nine_to_thirty_seven_without_duplicates` asserts total 37, first nine, full expansion and one unique card per Curation; `api_v1::curation_cards_cover_zero_one_nine_ten_and_membership_variants` asserts 0/1/9/10 counts, first-nine expansion at ten, unranked/tiered, tied first places, tracking-only zero score, one card per Curation, archived `includeHistorical` access and the corrected `historical` flag | PASS |
| T12 | CUR-08/09 | `ingest::watched_ingest_fulfills_wanted_curation_and_availability_reverses` drives a live watched synthetic drop through AutoIngest → Ingest → CurationReconcile, asserts three Paper Satellites requirements, one Wanted fulfillment, Readers completion and unchanged 209.240744 score, then deletes availability and asserts reversal without duplicate events | PASS (API/store with real watcher and synthetic audio) |
| T13 | CUR-08/11 | `curations::standalone_release_merge_repoints_a_curation_link_to_the_survivor`; `curations::curation_reconcile_requests_coalesce_and_the_handler_completes_one_job` | PASS (API/store) |
| T14 | CUR-09 | `curations::qualification_policy_preview_and_apply_change_collection_without_scores`; `api_v1::curation_completion_excludes_ignored_references_and_labels_zero_eligible` asserts 87 available / 10 ignored / 3 missing, actual 87.0%, adjusted 96.7% and null adjusted with a zero eligible denominator; `api_v1::curation_completion_reports_unavailable_unresolved_and_ambiguous` asserts distinct in-library/partial/missing/unavailable/unresolved/ambiguous/ignored counts and 14.3% actual vs 33.3% adjusted completion; UI labels "No eligible targets" and exposes Ignored counts | PASS |
| T15 | CUR-03/10 | `admin-ui` gate with 48 Playwright tests including `curations.spec.ts`: 200% reflow with long title, keyboard tab arrows, broken-artwork fallback, reports-only Curation-management denial and policy-save conflict; overflow `0` failures across 219 checks; axe `0` serious/critical across 146 route/theme combinations; Curation visual routes render | PASS |
| T16 | CUR-10/11 | `api_v1` Curation read/write authorization; `curation_entries_and_export_stay_on_the_requested_edition_after_activation` pins old-edition pages across activation and proves active-edition export, unknown-edition 404, unauthorized 403 for pages/export and byte-identical retry by an `admin_reports` account (no stale mixing or cached downloads); existing conflicts | PASS |
| T17 | CUR-11 | `security::every_published_admin_operation_is_behaviorally_authorized`; Curation read/write capability test | PASS |
| T18 | CUR-01/11 | `fetch.rs` tests cover blocked destinations, localhost mixed-address resolution, allowlisted loopback, inert script markup, unsupported/oversized content, redirect loops, cross-host revalidation, credential URLs, timeouts and slow origins; `api_v1::curation_missing_csv_neutralizes_formula_cells` proves `=`/`+` CSV neutralization; import formula rows are diagnosed/excluded; trusted refresh test | PASS |
| T19 | CUR-11/12 | Existing stale-preview/revision-conflict and coalesced-job tests; `api_v1::curation_parallel_edits_cancel_and_retry_conflict_cleanly` proves first-writer edit, 409 stale retry, title preservation, URL-import cancellation, lost-reply activation replay with no second generation, and prior active generation survival after an injected failed rebuild | PASS |
| T20 | CUR-08/11 | `api_v1::curation_scale_qualification` (explicit `--ignored` run) seeded 50,000 Artists, 100,000 Releases, 550,000 Tracks, 1,000 Curations, 500,000 entries, 500,000 observations/contributions and a 37-card Release; 100 warm samples per route; recorded `EXPLAIN (ANALYZE, BUFFERS)`; `pg_dump`/`pg_restore` restored 550,000 scale Tracks | PASS for the 550k synthetic workload, plans, local/external PostgreSQL 17 modes, dump/restore, derived rebuild and background ingest burst; all measured route targets pass; CSV export streams; forward-only migrations applied on fresh DBs rather than a historical upgrade |
| T21 | CUR-02/04/06 | `curations::combined_entry_split_preserves_the_parent_rank` | PASS (API/store) |
| T22 | CUR-06/10 | `curation_examples...` asserts top-global and missing-filtered Acclaim preserve global rank and distinct cohorts | PASS (API) |
| T23 | CUR-13 | `curations::url_import_job_fetches_and_extracts_ranked_html`; `curations::scheduled_refresh_creates_review_draft_without_replacing_the_edition`; trusted-refresh notification test | PASS (API/store) |
| T24 | CUR-14 | `curation_examples...` asserts overlap intersection 3/union 10; `api_v1` Curation admin test covers planner and saved views; T12 watched-ingest test now asserts the Readers daily progress snapshot `(3,3,0)` and retained fulfillment cause | PASS |
| T25 | CUR-15 | `curations::combined_entry_split_preserves_the_parent_rank`; `curations::portable_import...`; `curations::qualification_policy_preview...`; parser suite; `curation_examples...` round-trips all four portable fixtures; `reference_merge_moves_targets_preferences_and_redirects_once` performs the post-merge reference split and verifies redirect/retirement cleanup | PASS |

## Final gates executed at commit `395b542`

- `make check`: PASS — 4 component gates (`api`, `admin-ui`, `auth-ui`, `cli`).
- Full API gate: PASS — 41 checks, including the Curation database suite and fixture acceptance test.
- CLI gate: PASS — 18 checks.
- Admin UI gate: PASS with Node `22.23.4` / npm `10.9.8`.
- `make contracts-check`, `make versions`, CI hardening and ADR checks: PASS.
- `test:overflow`: PASS — 0 failures across 195 checks.

## Remaining qualification work

The S9 completion condition is not met. The specific remaining items are the
T15 accessibility/visual journey, the T20 scale and backup/restore workload,
the live watched-directory T12 journey, the broader T05/T06/T14/T16/T18/T19
edge-case matrices and a final all-test ledger after those are addressed.
