# Artist Deduplication (Phase 1 Refinements) & Artist Relationships (Phases 2–3) — Engineering Report

**Date:** 2026-12-10
**Governing ADRs:** [ADR-0007](../ADR/0007-canonical-catalog.md), [ADR-0016](../ADR/0016-ecosystem-versioning.md), [ADR-0048](../ADR/0048-administrative-catalog-deletion.md), [ADR-0058](../ADR/0058-release-edition-folding.md), [ADR-0063](../ADR/0063-artist-relationships.md) (`Accepted`)
**Production state:** Read-only diagnostics only. Zero production mutations, migrations, merges, or deployments were executed.

---

## 1. Revised Phase 1 Production Diagnostic Summary (`melodee_cma`)

Captured via a single `REPEATABLE READ READ ONLY` transaction against `pgsql.home.arpa` (`47,159` active Artists, `51,213` active Releases, `531,812` active Tracks; runtime `60.6s`, `348,193` candidate pairs evaluated).

| Metric | Initial Pass | Revised Pass | Change / Notes |
| --- | ---: | ---: | --- |
| Active Artists examined | 47,159 | 47,159 | — |
| `tier1_high` clusters (recommended `MERGE`) | 547 | **507** | Tightened high-risk short/punctuation/disambig guards |
| `tier1_high` Artist merges | 577 | **536** | 41 risky pairs demoted to `tier2_review` |
| `tier1_high` proposed canonical display-name renames | — | **101** | Separated survivor Artist ID from preferred display name |
| `tier2_review` pairs (`REVIEW`) | 1,113 | **1,161** | **109** surfaced as `high_priority_review` |
| `tier3_related` factual relationship candidates | 13,594 | **201** | `156` `backing_band_of` + `45` `side_project_of` |
| `compound-artist-credit-candidates.csv` (protected) | *(mixed above)* | **13,392** | Separated cleanly from factual Artist Relationships |
| `orphans.csv` (diagnostic only) | 1,643 | **1,643** | All 1,643 currently have 0 non-catalog refs |
| `release-attribution-candidates.csv` (diagnostic only) | 57 | **57** | Overlapping releases across distinct related Artists |
| Expected post-merge release collisions | 28 | **28** | For separate review via `scripts/ops/fold-duplicate-releases.sh` |

### 1.1 Canonical Display Name Recommendations (§2)
`scripts/ops/artist_dedup_lib.py::propose_canonical_display_name` separates **which DB record survives** from **which canonical display name should be shown** (`proposed_display_name`, `rename_required`, `display_name_confidence`, `display_name_evidence`):
- Examples surfaced in the revised plan: `Olivia Newton John` → `Olivia Newton-John`, `.N.O.R.E` → `N.O.R.E.`, `B. B. King` → `B.B. King`, `Celine Dion` → `Céline Dion`, `Leaves Eyes` → `Leaves' Eyes`.
- When approved and applied via `scripts/ops/merge-duplicate-artists.py`, the survivor's prior unambiguous name is preserved as an `ingestion` alias in the same transaction.

### 1.2 High-Confidence Merge Risk Review (§3)
All six flagged risky pairs (`Harm's Way`/`Harms Way`, `Frost*`/`Frost`, `Therapy`/`Therapy?`, `Free!!`/`Free`, `God`/`God?`, `TM`/`TM (PT)`) are now explicitly guarded and demoted to `tier2_review` with explicit `risk_flags` (`short_name_no_shared_release`, `identity_punctuation_diff_no_overlap`, `geo_or_disambig_no_overlap`, `both_own_releases_no_overlap`).

### 1.3 Prioritized Review Candidates & Illustrative Examples Check (§4)
- **Why `Billy Joel` / `Joel, Bill` is absent from the production plan**: Confirmed directly in the `melodee_cma` snapshot — `Billy Joel` (`18` releases) exists, while `Joel, Bill` does **not** exist in production (it was an illustrative example; verified by unit and disposable-DB integration tests).
- **Confirmed present in `melodee_cma` for review**: `Matchbox Twenty` (2r) / `Matchbox 20` (1r), `Salt-N-Pepa` (7r) / `Salt-N-Peppa` (1r), `Paleface` (4r) / `Paleface Swiss` (2r), `Sananda Maitreya` (6r) / `Terence Trent D'Arby` (5r), `Kanye West` (5r) / `Ye` (2r), `The Beatles` (46r) / `Beatles` (1r), `The Beach Boys` (36r) / `Beach Boys` (2r), `The Carpenters` (17r) / `Carpenters` (8r), `Snoop Dogg` (43r) / `Snoop Doggy Dogg` (4r).

---

## 2. Compound Artist Credit Root-Cause Investigation (Read-Only, §6)

### Confirmed Production Counts (`melodee_cma`, 47,159 Active Artists)
- **Track-credit-only Artists (`release_count = 0`, `track_credit_count > 0`)**: **20,751** (44.0% of all Artists!)
- Artists containing `/`: **8,162** (e.g., `Nas/Kanye West`, `Joel Corry/MNEK`, `Spike Wilner/Ryan Kisor/...`)
- Artists containing ` & `: **2,804** (e.g., `Martin Garrix & U2`, `Busta Rhymes & J Dilla`)
- Artists containing `, `: **1,655** (e.g., `Joel Corry, Raye, David Guetta`, `Paleface Swiss, LANDMVRKS`)
- Artists containing ` x `: **463** (e.g., `Joel Corry X Mnek`, `Busta Rhymes X J Dilla`)
- Artists containing `feat.`/`ft.`/`featuring`: **20** (e.g., `U2 Feat. Ed Sheeran & Taras Topolia`)

### Confirmed Root Causes in Repository Code
1. **Intentional conservative track-billing split (`api/crates/melodee-domain/src/credit.rs:286-318`)**: `parse_billing()` intentionally splits **only** on explicit featured markers (`featuring`, `feat.`, `feat`, `ft.`). Delimiters `&`, `and`, `/`, `,`, and `x` are deliberately **not** split points so legitimate band names (`Simon & Garfunkel`, `Earth, Wind & Fire`, `AC/DC`, `Crosby, Stills, Nash & Young`) are never corrupted.
2. **Release main-artist billing does not call `parse_billing()` (`api/src/ingest/pipeline.rs:1965`)**: `MainArtistInput::Billing` passes the raw `ALBUMARTIST` tag directly to `resolve_or_create_artist_scoped(..., Some("ingestion"))`, which is why the 20 `feat.`/`ft.` Artists (such as `U2 Feat. Ed Sheeran & Taras Topolia`) were created when `ALBUMARTIST` carried a featured credit.
3. **Source file tags**: Many multi-artist audio files store `/` or `,` delimited artist lists in a single `ARTIST` tag instead of repeated Vorbis/ID3 frames.

### Architectural Assessment & Recommendation
- **Existing canonical catalog architecture already supports multi-artist credits without new tables**: `track_artist_credit (track_id, artist_id, role, position, billing_text)` and `release_credit (release_id, artist_id, role, position)` already model primary, featured, and collaborative participation while preserving original `billing_text`.
- **Recommendation (separate future work, out of current scope)**: Add a conservative ingestion-time multi-value tag splitter for explicit multi-frame tags / `ALBUMARTIST` featured markers (routing ambiguous `/` or `,` tags to review rather than auto-splitting ensembles), plus an operator-reviewed credit-splitting maintenance tool. Do **not** auto-split or delete compound Artists during Phase 1–3.

---

## 3. Existing Metadata Provider Assessment (§8)

- **Confirmed finding (`api/src/metadata.rs`)**: `DecentDbAdapter` and `SnapshotDocument` currently provide flat entity lookups (`Artist`, `Release`, `Track` names and external identifiers). They do **not** yet export or ingest MusicBrainz Artist-to-Artist relationship tables (`l_artist_artist`).
- **Initial relationship population path**: Combine the **201** factual relationship candidates in `related-artists-candidates.csv` (`156` backing bands + `45` side projects) with manually verified relationships (including `Colin Hay` ↔ `Men at Work` and `Colin Hay Band` ↔ `Colin Hay`) imported via `scripts/ops/import-artist-relationships.py` through the authenticated Admin API.

---

## 4. Phases 2 & 3 Implementation & Verification Evidence

### Implemented Components
- **Schema**: [api/migrations/0097_artist_relationships.sql](../../api/migrations/0097_artist_relationships.sql) registered in [api/src/store/migrate.rs](../../api/src/store/migrate.rs) — full partial-date `NULLS NOT DISTINCT` uniqueness (excluding `ended`), leap-year/calendar-date `CHECK` constraints, symmetric `collaborates_with` ordering (`source_artist_id < target_artist_id`), partial verified indexes, and `artist_relationship_evidence`.
- **Rust Domain & Store**: [melodee-domain/src/artist_relationship.rs](../../api/crates/melodee-domain/src/artist_relationship.rs), [public_id.rs](../../api/crates/melodee-domain/src/public_id.rs), [api/src/store/artist_relationships.rs](../../api/src/store/artist_relationships.rs), [api/src/store/deletion.rs](../../api/src/store/deletion.rs).
- **Native API & Contracts (`ADR-0016` `MINOR`)**: [api/src/http/api/artist_relationships.rs](../../api/src/http/api/artist_relationships.rs), [api/src/http/api/mod.rs](../../api/src/http/api/mod.rs), [api/openapi/v1/openapi.json](../../api/openapi/v1/openapi.json) re-vendored into `admin-ui`, `auth-ui`, `cli`, and `website` (`222` paths, `275` operations, `114` admin operations, `331` schemas).
- **Centralized Deterministic Relationship-Aware Search**: [api/src/store/query.rs](../../api/src/store/query.rs) (`search_artists_page` + `search_artist_ids_ranked`), wired into Native `/api/v1/search`, OpenSubsonic `/rest/search3.view` ([subsonic.rs](../../api/src/compat/subsonic.rs)), and Jellyfin `MusicArtist` search ([jellyfin.rs](../../api/src/compat/jellyfin.rs)).
- **Admin UI**: [ArtistRelationshipsPanel.tsx](../../admin-ui/src/features/catalog/ArtistRelationshipsPanel.tsx) mounted on [ArtistDetailPage.tsx](../../admin-ui/src/features/catalog/ArtistDetailPage.tsx), plus `patchJson` in [transport.ts](../../admin-ui/src/api/transport.ts) and typed helpers in [endpoints.ts](../../admin-ui/src/api/endpoints.ts).
- **API-Only Bulk Import**: [scripts/ops/import-artist-relationships.py](../../scripts/ops/import-artist-relationships.py) (no `--direct-db`, resolves Phase 1 merge redirects via API, deduplicates consolidated pairs, idempotent).

### Before-and-After Search Performance Benchmark (47,000 Artists + 5,000 Aliases + 10,000 Verified Relationships)

Measured on disposable PostgreSQL 18 (`EXPLAIN ANALYZE`, 10 runs per query):

| Query Workload (47,000 Active Artists) | p50 (ms) | p95 (ms) |
| --- | ---: | ---: |
| BEFORE: exact `'colin hay'` (`name_key` only) | 7.41 ms | 7.50 ms |
| AFTER: exact `'colin hay'` + allowlisted alias + 1-hop verified relationships | **18.56 ms** | **19.05 ms** |
| BEFORE: prefix `'artist 100'` (`name_key` only) | 8.51 ms | 9.04 ms |
| AFTER: prefix `'artist 100'` + 20 seeds × 25/seed bounded 1-hop | **19.76 ms** | **21.05 ms** |

---

## 5. Proposed Production Rollout & Maintenance Sequence (For Separate Approval)

1. **Back up production database**: `pg_dump` `melodee_cma` on `pgsql.home.arpa` to `/home/melodee/backups/` and verify archive readability.
2. **Deploy updated `melodee-api` & `melodee-admin-ui` images** (applies forward-only migration `0097_artist_relationships.sql`, zero destructive changes).
3. **Review and approve `duplicate-artists-plan.csv`** (confirming `MERGE`/`SKIP`/`REVIEW` rows and any `proposed_display_name` renames) and record its exact `SHA-256`.
4. **Maintenance window**: Pause ingestion jobs (`job_limit_revision.paused = true`), run `merge-duplicate-artists.py --plan <approved.csv>` (dry-run), verify zero errors, then run `--apply --approved-plan-sha256 <sha> --actor steven`.
5. **Post-merge release fold (separately reviewed)**: Run `scripts/ops/fold-duplicate-releases.sh` (dry-run first, then `--apply`) for the ~28 newly exposed release collisions.
6. **Regenerate `orphans.csv` and `release-attribution-candidates.csv`** against post-merge production state.
7. **Import & verify initial factual Artist Relationships**: Review `related-artists-candidates.csv` (201 rows) + add `Colin Hay` → `Men at Work` (`member_of`), run `scripts/ops/import-artist-relationships.py` (dry-run then `--apply` via Admin API), and verify `Colin Hay` / `Colin Hay Band` / `Men at Work` discovery across Native, OpenSubsonic, and Jellyfin clients.
8. **Resume ingestion** (`job_limit_revision.paused = false`).
