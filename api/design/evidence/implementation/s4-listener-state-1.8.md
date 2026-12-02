# S4 listener state and query — implementation evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Starting HEAD:** `a2865c5` (clean)
**Candidate:** working tree; no commit created by the agent.
**Scope:** S4-01 MQL, S4-02 playlists, listener preferences/genres, S4-03 user-state
portability, S4-04 listening history/charts and the S4 exit vertical proof.
Automated and disposable verification only; not a production or independent
security claim.

## Implemented

| Packet | Delivered |
|---|---|
| S4-01 MQL | `src/mql/{mod,parser,compile}.rs`: `mql/1` grammar, 18-field typed registry, precedence, escapes, null semantics, positioned errors, bounds (2,000 bytes/100 nodes/depth 8/100 list/200 chars), parameterized SQL with server-injected account, deterministic `(title_key,id)` keyset pages; `GET /mql/fields`, `POST /mql/validate`, `POST /mql/execute`; `docs/mql.md` |
| S4-02 Playlists | migration `0052`, `store::playlists`, static/dynamic/concert, occurrence ids independent of Track ids (intentional repeats), sections/notes, revisioned metadata/entries/moves/reorder, create/append/replace imports with idempotency receipts, revision-bound export, unavailable marking, optional artwork, merge/split journaling, visibility; `docs/playlists.md` |
| Preferences & genres | migration `0051`, closed 129-entry registry (128 ID3 baseline + Christmas), 45 aliases, ingestion capture from ffprobe tag, editor assignment, independent favorite/rating/dislike, preferences, autoplay candidates excluding dislikes/excluded genres without affecting explicit search/playback; `docs/listener-state.md` |
| S4-03 Portability | migration `0053`, `store::portability`, `melodee-user-state/1` export with SHA-256 digest, preview plans with per-item decisions and idempotency, revision-bound bounded apply, unresolved review/resolve, separate historical summaries, durable `ImportState` handler; `docs/user-state-portability.md` |
| S4-04 History/charts | `store::history`, `GET /history`, `/history/recent`, `/stats/listening`; qualification-only reporting, unbounded-prefetch rejection by construction, IANA timezone local-day buckets, bounded charts and ranges; `docs/listening-history.md` |
| S4 exit | `tests/api_v1.rs::s4_vertical_proof_preserves_listener_state_across_releases_import_and_replacement` |

## S4 exit acceptance results (disposable)

| Step | Result |
|---|---|
| 1. Canonical Track represented by two Releases | PASS — second Release ingested from the same recordings; one canonical Track row, two memberships |
| 2. Favorite and rate | PASS — independent facts stored |
| 3. Access through alternate Release | PASS — the compilation detail exposes the same Track public id and listener state |
| 4. Preferences consistent | PASS — genre exclusion + preference round-trip |
| 5. Static, dynamic, concert playlists | PASS — repeated Track kept two occurrence ids; dynamic evaluates saved MQL; concert metadata and sections |
| 6. Export/import listener state | PASS — A's document previewed and applied into account B (favorites, rating, playlists); imported dynamic playlist evaluates against B's state |
| 7. Reconcile legacy duplicate identities | PASS — unresolved legacy reference reviewed, resolved to the canonical Track, later previews resolve it |
| 8. Report qualifying playback | PASS — 30 s of a 40 s Track qualifies; duplicate delivery remains one event |
| 9. History and charts | PASS — history returns the play; totals/top Track/Artist reflect it; imported dated evidence does not count |
| 10. Canonical correction / preferred replacement | PASS — explicit preferred-asset replacement through the admin endpoint |
| 11. State and occurrence identity survive | PASS — favorite, rating, history and both playlist occurrence ids unchanged after replacement |

Additional targeted suites: `mql_validates_types_with_positions_and_executes_parameterized_queries`,
`listener_state_keeps_favorite_rating_dislike_and_genre_exclusions_separate`,
`playlists_support_entries_revisions_modes_import_export_and_merge`,
`listening_history_and_charts_report_only_qualified_account_plays`,
`user_state_portability_previews_applies_and_round_trips`, plus parser/compiler
unit tests and the genre seed/Rust drift test.

## Boundaries and remaining qualification

* No real historical export was read or applied; the synthetic document is
  generated in-test.
* No real corpus, NAS, provider or client was involved. MQL/playlist/history
  performance at 40K/150K/600K is S6 work and has not been measured for the new
  queries yet.
* Playlist artwork is managed through the existing admin artwork surface; there is
  no owner-facing upload UI in this repository.
* Dynamic playlist evaluation is bounded per request; there is no server-side
  caching of dynamic results.
* The S4 exit proof is disposable and does not replace Android/MeloAmp/CLI
  qualification, independent security review or production approval.
