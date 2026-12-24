# Melodee · Curations, Acclaim & Accolades — End-to-End Autonomous Implementation Plan

> **Mission objective (single continuous goal):** Deliver the complete **Curations, Acclaim, and Accolades** feature (`CUR-01` through `CUR-15`, acceptance scenarios `T01` through `T25`) end-to-end across the Rust API, PostgreSQL schema, OpenAPI v1 contract, `melodee-cli`, `admin-ui`, and user documentation in `docs/` on branch `feat/curations-acclaim-accolades`.
>
> **Execution mode:** Continuous, unattended end-to-end delivery. **Do NOT stop after individual stages to ask for intermediate sign-off.** Use Stages `S1`–`S9` below as internal build-and-verify checkpoints so the workspace compiles and passes gates continuously as you progress, updating the Status column below as each stage reaches `VERIFIED`. Stop only when the entire mission (`S1`–`S9`) is `VERIFIED` and `make check` passes (or if an external environment blocker makes continuation impossible).

---

## Internal stage checklist & live status ledger

Status vocabulary: `NOT STARTED`, `IN PROGRESS`, `IMPLEMENTED`, `VERIFIED`, or `BLOCKED (<exact external blocker>)`. Never mark a stage `VERIFIED` without running its verification commands and observing literal passing results.

| Stage | Scope | Status | Internal checkpoint / required proof |
|---|---|---|---|
| **S1** — Governing ADRs (`0106`–`0109`) & baseline check | `design/ADR/` | `NOT STARTED` | Confirm baseline; record owner-authorized ADRs `0106`–`0109` (`amends: []`, `supersedes: []`, using `refines`/`related_adrs` only); update `design/ADR/README.md`; `python3 scripts/adr.py check --baseline-ref origin/main` green |
| **S2** — Domain types, pure `score_micros` math, migrations & portable/CSV/Markdown/XLSX/manual store | `melodee-domain`, `api/migrations/`, `api/src/store/` | `NOT STARTED` | Pure-Rust 256-bit `isqrt` matches all 10 [expected-acclaim.csv](examples/expected-acclaim.csv) rows; migrations `0124+` registered in `api/src/store/migrate.rs` (zero `BYTEA`); JSON/CSV/TSV/Markdown/XLSX/manual draft preview + atomic edition publication (`T02`, `T03`, `T09`, `T25` store-level) |
| **S3** — Reference resolution, 1-to-many & merge/split, `ADR-0086`/`ADR-0048` hooks, preferences & coalesced reconciliation | `api/src/store/`, `api/src/job_handlers.rs` | `NOT STARTED` | Matching, combined-entry subposition split, reference merge & post-merge split, qualification policy overrides (`T05`, `T06`, `T08`, `T21`, `T25`); `ADR-0053`/`ADR-0072` `Partial` coupling (`T14`); synchronous `curation_catalog_link` repointing in `api/src/store/artist_merge.rs`; coalesced `curation_reconcile` watcher fulfillment (`T12`, `T13`) |
| **S4** — Bounded public HTTPS fetch, single & multi-page HTML/template extraction & scheduled refresh | `api/Cargo.toml`, `api/src/` | `NOT STARTED` | `MELODEE_CURATION_FETCH_*` env-only policy (`ADR-0073`, `ADR-0096`, `ADR-0103`); DigitalDreamDoor & DMDB templates + generic HTML/text extractors; multi-page loop/gap detection, scheduled checks, trusted refresh thresholds & change notifications (`T01`, `T18`, `T19`, `T23`) |
| **S5** — Admin HTTP contract + CLI parity Slice 1 (Sources, Imports, Curations, Entries, References, Policies & Missing CSV) | `api/src/http/`, `api/openapi/`, `cli/`, `admin-ui/src/api/` | `NOT STARTED` | Routes implemented + authorized (`admin_reports`\|`admin_catalog` reads, `admin_catalog` writes, automation scopes); `make contracts` + `make contracts-check` green; CLI `curation` & `reports curation-missing` match [expected-missing.csv](examples/expected-missing.csv) (`T07`, `T16`, `T17`, `T25`) |
| **S6** — Admin HTTP contract + CLI parity Slice 2 (Acclaim, Explanations, Release/Artist cards, Extended Analytics, Acquisition Planner & Repair) | `api/src/http/`, `api/openapi/`, `cli/`, `admin-ui/src/api/` | `NOT STARTED` | Global & selected Acclaim, explanations, Release/Artist cards, Overview/Completion/Overlap/By-Artist/Missing-Artists/Decade-Genre/Progress/Saved-Views/Acquisition-Planner endpoints + CLI parity; `make contracts-check` + `cli` gate green (`T09`–`T11`, `T22`, `T24`) |
| **S7** — Admin UI Part 1 (Navigation, Curations index, Approved Curation Detail, Import/Diff editor, Sources & Match Review) | `admin-ui/` | `NOT STARTED` | Overflow-checked navigation, Curations index, approved Curation Detail ([mockup](mockups/curation-detail-light.png) layout with 2-decimal Acclaim, 4-cover collage / `curation` artwork override, pre-tab recounting, grid/table toggle, Wanted bookmark, export), Import/Refresh editor, Sources/schedules, Match Review with merge/split (`T01`–`T06`, `T14`, `T15`, `T23`, `T25`) |
| **S8** — Admin UI Part 2 (Release 37-card grid, Missing Reference detail, Artist view, Acclaim, Missing/Wanted & Extended Reports/Planner) | `admin-ui/` | `NOT STARTED` | Release detail Acclaim + Accolades + `Featured in N Curations` (9 + `"View all 37"`), Missing Reference detail, Artist Curations, Acclaim report + explanation drawer, Consolidated Missing/Wanted, Overlap/Progress/By-Artist/Saved-Views/Acquisition Planner & Policy Settings (`T07`, `T10`, `T11`, `T15`, `T22`, `T24`) |
| **S9** — End-to-end qualification (`T01`–`T25`), scale benchmark (`T20`), user docs & full repository gates | `tests/`, `docs/`, `design/STATUS.md` | `NOT STARTED` | All `T01`–`T25` scenarios pass against disposable stack; 550k-track / 1,000-curation / 500k-entry scale benchmark (`T20`); backup/restore in bundled & external Postgres; user/operator docs in `docs/`; changelogs complete; `make check` green |

---

## 1. Non-negotiable repository & coding-agent guardrails

Read these documents before making any code edits:
1. Root [`AGENTS.md`](../../AGENTS.md), [`design/ADR/README.md`](../ADR/README.md), [`design/ADR/0000-template.md`](../ADR/0000-template.md), and [`api/design/DECISIONS.md`](../../api/design/DECISIONS.md).
2. All 12 Curations specification files in [`design/curations/`](README.md): [`PRD.md`](PRD.md), [`UI.md`](UI.md), [`REPORTS.md`](REPORTS.md), [`ACCLAIM.md`](ACCLAIM.md), [`IMPORT.md`](IMPORT.md), [`MATCHING.md`](MATCHING.md), [`SPEC.md`](SPEC.md), [`API-CLI.md`](API-CLI.md), [`OPERATIONS.md`](OPERATIONS.md), [`IMPLEMENTATION.md`](IMPLEMENTATION.md), [`ACCEPTANCE.md`](ACCEPTANCE.md), and [`examples/README.md`](examples/README.md).

### Hard rules that break CI or repository governance if violated

1. **Branch discipline:** Work exclusively on `feat/curations-acclaim-accolades` (never on `main`). Commit cleanly at verified stage boundaries if helpful, but do not push, tag, or create releases unless instructed.
2. **ADR governance & historical-integrity check (`scripts/adr.py check --baseline-ref origin/main`):**
   - When launched with explicit owner authorization in your prompt for the ratified `design/curations/` architecture (`ab832af`), create `ADR-0106` through `ADR-0109` directly in `design/ADR/` as `status: Accepted` recording exact owner provenance (`date_recorded`, `date_proposed`, `date_accepted`, `decision_authority`, `decision_reference`, `status_authority`, `status_reference`). If launched *without* owner approval in the prompt, leave them `Proposed` and ask once.
   - **CRITICAL `scripts/adr.py` rule:** All four Curations ADRs are **additive** — set `amends: []` and `supersedes: []`, and express upstream relationships using **`refines: [...]` and `related_adrs: [...]` ONLY**. Setting `amends` or `supersedes` requires editing established `Accepted` ADRs (`amended_by` / `superseded_by`), which fails `python3 scripts/adr.py check --baseline-ref origin/main` without a human-reviewed entry in `design/evidence/adr-governance/authorizations.json` (which an agent must NEVER edit!). Never modify any existing file `0001-*.md` through `0105-*.md`.
3. **Zero binary data (`BYTEA`) in PostgreSQL (`D15`):**
   - Never add a `BYTEA` column or encoded binary payload to any PostgreSQL table.
   - Never use `sqlx::migrate!` (its ledger uses `BYTEA`). Register every new SQL migration manually in `api/src/store/migrate.rs`.
   - Uploaded CSV/TSV/JSON/HTML/Markdown/XLSX files are parsed in memory or bounded `/var/lib/melodee` scratch into UTF-8 draft rows; curator cover overrides use the existing filesystem `artwork` subsystem ([`ADR-0100`](../ADR/0100-artwork-discovery-and-replacement.md), [`ADR-0101`](../ADR/0101-configurable-maximum-artwork-image-size.md)) with a `curation` owner kind.
4. **No phantom catalog rows (`ADR-0007`):**
   - Unowned albums and missing artists live in `curation_reference` — **never** create empty/unplayable rows in `artist`, `release`, or `track`.
5. **No floating-point Acclaim math:**
   - `f64::sqrt` and `f32::sqrt` are **prohibited** for Acclaim scoring. Use pure `#![forbid(unsafe_code)]` 256-bit integer Newton–Raphson `isqrt` and store contributions/totals as `BIGINT` micro-points (`score_micros`, $10^{-6}$ units).
6. **Incremental OpenAPI + CLI + Admin UI lockstep (`ADR-0016`, `ADR-0031`):**
   - `melodee-cli` fails its precheck gate if `api/openapi/v1/openapi.json` declares operations not covered by `cli`'s generated operation catalog (`cli/src/contract.rs`), and `admin-ui` fails `contract:check` on schema/validator drift.
   - **Never add unimplemented stub routes to `api/openapi/v1/openapi.json` ahead of their handlers and CLI commands.** Whenever you add routes to `api/openapi/v1/openapi.json` (`S5` and `S6`), immediately synchronize all consumers:
     ```sh
     make contracts
     npm --prefix admin-ui run contract:generate
     npm --prefix admin-ui run contract:generate:responses
     npm --prefix admin-ui run contract:generate:matrix
     make contracts-check
     ```
   - Never hand-edit vendored OpenAPI copies (`admin-ui/contracts/...`, `auth-ui/contracts/...`, `cli/contracts/...`) or generated files.
7. **Changelogs (`AGENTS.md`):**
   - Update `CHANGELOG.md` (root), `api/CHANGELOG.md`, and `cli/CHANGELOG.md` under `## [Unreleased]` (`Added`) citing `ADR-0106`–`ADR-0109`. Never bump `VERSION` or `versions.lock.json`.
8. **Disposable test isolation:**
   - Never touch production databases, NAS mounts, or personal media. Run all tests (`T01`–`T25`) offline against disposable PostgreSQL instances, temporary directories, synthetic audio, and local mock HTTP servers. Never bypass SSRF, TLS, auth, or anti-bot boundaries.

---

## 2. Verified repository baseline & exact touchpoints

- **Baseline commit:** `ab832af` (`main`, product/API `1.19.0`, Admin UI `2026.12.13`, Auth UI `2026.12.4`, CLI `2026.12.13`).
- **Highest allocated ADR:** `ADR-0105` → allocate `ADR-0106` through `ADR-0109` (re-check `design/ADR/` first).
- **Highest SQL migration:** `api/migrations/0123_runtime_setting.sql` (version `123` in `api/src/store/migrate.rs`) → allocate forward starting at `0124_*`.

| Subsystem | Existing repository files | Required integration |
|---|---|---|
| Pure domain IDs & job kinds | `api/crates/melodee-domain/src/public_id.rs`, `api/crates/melodee-domain/src/jobs.rs` | Keep `melodee-domain` pure (`api/tests/domain_layering.rs` enforces zero I/O, `tokio`, `sqlx`, HTTP). Add `kind::{CurationSource, Curation, CurationEdition, CurationEntry, CurationReference, CurationImport, CurationSavedView}` and `JobKind::{CurationImport, CurationReconcile, CurationRefreshCheck}` (updating `JobKind::ALL`). |
| Forward migration runner | `api/src/store/migrate.rs` | Register every new `api/migrations/012X_*.sql` file in `MIGRATIONS` with sequential integer `version`. |
| Text & edition folding | `api/crates/melodee-domain/src/text.rs`, `api/migrations/0092_release_edition_folding.sql`, `api/migrations/0095_extended_edition_folding.sql` | Reuse `DisplayText`, `search_key`, and canonical release edition-folding ([`ADR-0058`](../ADR/0058-release-edition-folding.md), [`ADR-0062`](../ADR/0062-extended-release-edition-folding.md)). |
| Release merge & hard deletion | `api/src/store/artist_merge.rs` (`merge_release` & artist merge), `api/src/store/deletion.rs` | [`ADR-0086`](../ADR/0086-standalone-release-merge.md) and [`ADR-0074`](../ADR/0074-artist-merge-with-release-mapping.md) **hard-delete** the merged-away `release` row (`cleanup: deleted`) and insert into `release_merge`. Synchronously repoint `curation_catalog_link.release_id = target.id` inside that transaction before deleting `source.id`. [`ADR-0048`](../ADR/0048-administrative-catalog-deletion.md) deletions leave `release_id = NULL` with no `release_merge` survivor. |
| Release completeness | `api/src/store/completeness.rs` (`source_observation`) | Couple `Partial` directly to [`ADR-0053`](../ADR/0053-release-completeness-report.md) `source_observation` track-count shortfalls and [`ADR-0072`](../ADR/0072-review-queue-linked-track-deletion.md) review-linked Track deletions. |
| Optional MusicBrainz mirror | `api/src/musicbrainz_mirror.rs` ([`ADR-0104`](../ADR/0104-local-musicbrainz-postgresql-mirror.md)) | Use when configured to map edition `musicbrainzReleaseId` → `musicbrainzReleaseGroupId` and corroborate identities; all workflows MUST pass when unconfigured. |
| Public HTTPS fetch & SSRF guards | `api/src/provider_artwork.rs` ([`ADR-0096`](../ADR/0096-public-https-artwork-image-fetch.md), [`ADR-0103`](../ADR/0103-bounded-revalidated-redirects-for-manual-artwork-url-fetch.md)) | Implement a dedicated `MELODEE_CURATION_FETCH_*` fetcher with public-IP DNS validation, socket pinning, scheme/port/userinfo checks, manual redirect & pagination hop revalidation, per-origin concurrency caps, and conditional `ETag`/`Last-Modified` refresh reads. |
| Environment configuration | `api/src/config.rs`, `api/src/http/api/system.rs` ([`ADR-0073`](../ADR/0073-read-only-configuration-and-doctor.md)) | Parse `MELODEE_CURATION_FETCH_*` from env and expose read-only in system configuration. |
| Artwork owner kinds | `api/src/artwork.rs`, `api/src/store/artworks.rs` ([`ADR-0100`](../ADR/0100-artwork-discovery-and-replacement.md)) | Add `curation` owner kind for curator cover overrides; fall back to deterministic 4-cover collage from available linked Releases in source order. |
| Notifications | `api/src/store/notifications.rs` | Reuse existing bounded in-app/notification delivery for scheduled refresh changes and first-time Curation completion transitions (`CUR-08`, `CUR-13`). |
| Capabilities & automation scopes | `api/migrations/0012_operations.sql`, `api/src/auth/automation.rs`, `api/src/http/api/mod.rs` | Interactive reads: `admin_reports` OR `admin_catalog`. Interactive writes: `admin_catalog` (no 5-min step-up per [`ADR-0102`](../ADR/0102-catalog-curation-without-recent-auth-step-up.md)). Jobs: `admin_catalog` OR `admin_jobs`. Enforce matching automation scopes (`reporting.read`, `catalog.admin.read`, `catalog.admin.write`, `operations.write`). |
| Admin UI shell & design system | `admin-ui/src/app/AppShell.tsx`, `admin-ui/src/app/navigation.ts`, `admin-ui/src/app/router.tsx`, `admin-ui/src/design-system/` | Preserve all 7 existing top tabs (`Dashboard`, `Library`, `Ingest`, `Devices`, `API`, `Reports`, `Settings`) and sidebar groups (`Storage`, `API & Integrations`, etc.). Run `npm --prefix admin-ui run test:overflow` before keeping an 8th top tab. |
| CLI admin surface | `cli/src/admin.rs`, `cli/src/contract.rs`, `cli/src/output.rs` | Keep CLI 100% API-only ([`ADR-0024`](../ADR/0024-api-only.md)), streaming all pages for exports, machine output on `stdout`, progress on `stderr`. |

---

## 3. Technical blueprint (Arithmetic, Schema, & Indexing)

### 3.1 Pure-Rust 256-bit integer Acclaim arithmetic (`score_micros`)

Formula ([`ACCLAIM.md`](ACCLAIM.md)):
- Effective weight: $W = W_{\text{curation}} \times W_{\text{source}}$, each in $[0, 10]$ with up to 4 decimal places ($w \in [0, 100\_000]$ scaled by $10^4$, so $W_{\text{scaled}} = w_{\text{curation}} \times w_{\text{source}} \in [0, 10^{10}]$ scaled by $10^8$).
- Exact zero-dependency `#![forbid(unsafe_code)]` calculation in `api/crates/melodee-domain/src/acclaim.rs` using a small 256-bit unsigned integer (`[u64; 4]` with Newton–Raphson `isqrt`):
  - If $W_{\text{scaled}} == 0$ or excluded: return `0`.
  - Base term (scaled by $10^{32}$ points = $10^{26}$ micro-points): $\text{base} = 10 \times W_{\text{scaled}} \times 10^{24}$.
  - Radical term:
    - Unranked eligible inclusion or named tier without exact rank: $\text{rad} = 0$.
    - Positive published rank $r \in [1, 10\_000\_000]$:
      $$\text{rad} = \text{isqrt}\!\left(\left\lfloor \frac{(90 \times W_{\text{scaled}})^2 \times 10^{48}}{r} \right\rfloor\right)$$
      (Maximum numerator is $(9 \times 10^{11})^2 \times 10^{48} = 8.1 \times 10^{71} < 2^{240} < 2^{256}$, so it never overflows `U256` and yields 32 decimal digits of precision before rounding!)
  - Final half-up rounding to micro-points ($10^{-6}$):
    $$\text{score\_micros} = \left\lfloor \frac{\text{base} + \text{rad} + 5 \times 10^{25}}{10^{26}} \right\rfloor$$
  - Verified exact outputs against [`examples/expected-acclaim.csv`](examples/expected-acclaim.csv) ($W = 1.0 \implies W_{\text{scaled}} = 10^8$):
    - `#1` $\to 100\_000\_000$; `(2, 3, 2)` $\to 209\_240\_744$; `(4, 2)` $\to 128\_639\_610$; `(3, 3)` $\to 123\_923\_048$; `(7, 4)` $\to 99\_016\_803$; `#5` $\to 50\_249\_224$; `#6` $\to 46\_742\_346$; `#8` $\to 41\_819\_805$; `#9` $\to 40\_000\_000$; `#10` $\to 38\_460\_499$.

### 3.2 Relational schema blueprint (`api/migrations/0124+`, zero `BYTEA`)

1. **`curation_source`**: `id`, `public_id`, `source_key` (`UNIQUE`, `^[a-z0-9][a-z0-9.-]{0,99}$`), `display_name`, `provenance_kind` (`editorial`, `commercial`, `community`, `award`, `aggregate`, `personal`), `canonical_origin`, `weight_scaled` (`0..=100000`, default `10000`), `default_template_key`, `extraction_profile JSONB`, `refresh_schedule_id BIGINT REFERENCES job_schedule(id) ON DELETE SET NULL`, `trusted_refresh BOOLEAN DEFAULT false`, `trusted_max_delta_pct SMALLINT DEFAULT 10`, `last_etag TEXT`, `last_modified_header TEXT`, `last_checked_at TIMESTAMPTZ`, `last_succeeded_at TIMESTAMPTZ`, `last_error_code TEXT`, `archived_at TIMESTAMPTZ`, `revision BIGINT DEFAULT 1`, `created_at`, `updated_at`.
2. **`curation`**: `id`, `public_id`, `source_id`, `curation_key`, `title`, `classification`, `ordering` (`ranked`, `chronological`, `alphabetical`, `unranked`, `custom`), `ranking_basis`, `genre`, `period`, `market`, `criteria`, `description`, `tags JSONB DEFAULT '[]'`, `exclusions JSONB DEFAULT '[]'`, `qualification_overrides JSONB DEFAULT '{}'`, `scoring_enabled BOOLEAN DEFAULT true`, `weight_scaled` (`0..=100000`, default `10000`), `active_edition_id BIGINT`, `state` (`draft`, `active`, `archived`), `revision BIGINT DEFAULT 1`, `created_at`, `updated_at`, `UNIQUE (source_id, curation_key)`.
3. **`curation_edition`**: `id`, `public_id`, `curation_id`, `edition_key`, `curator`, `source_url`, `published_date DATE`, `updated_date DATE`, `content_digest TEXT NOT NULL`, `parser_version TEXT NOT NULL`, `expected_size INTEGER`, `entry_count INTEGER NOT NULL`, `target_count INTEGER NOT NULL`, `is_partial BOOLEAN DEFAULT false`, `published_by TEXT NOT NULL`, `published_at TIMESTAMPTZ DEFAULT now()`, `UNIQUE (curation_id, edition_key)`.
4. **`curation_entry`** (immutable once published): `id`, `public_id`, `edition_id`, `position INTEGER NOT NULL CHECK (position >= 1)`, `published_rank INTEGER CHECK (published_rank IS NULL OR published_rank BETWEEN 1 AND 10000000)`, `raw_rank_label TEXT`, `tier TEXT`, `printed_artist TEXT NOT NULL`, `printed_release TEXT NOT NULL`, `printed_year SMALLINT`, `raw_excerpt TEXT NOT NULL`, `page_locator TEXT`, `mb_release_group_id UUID`, `mb_release_id UUID`, `mb_artist_id UUID`, `excluded_reason TEXT`, `note TEXT`, `UNIQUE (edition_id, position)`.
5. **`curation_reference`**, **`curation_reference_redirect`**, & **`curation_reference_merge`**:
   - `curation_reference`: `id`, `public_id`, `preferred_artist`, `artist_key`, `canonical_artist_id BIGINT REFERENCES artist(id) ON DELETE SET NULL`, `title`, `title_key`, `canonical_title_key`, `original_year SMALLINT`, `release_kind`, `disambiguation`, `mb_release_group_id UUID`, `mb_artist_id UUID`, `verified_missing BOOLEAN DEFAULT false`, `retired_at TIMESTAMPTZ`, `revision BIGINT DEFAULT 1`, `created_at`, `updated_at`. Partial unique index on `mb_release_group_id WHERE mb_release_group_id IS NOT NULL AND retired_at IS NULL`.
   - `curation_reference_redirect`: acyclic `(from_reference_id PRIMARY KEY, to_reference_id, actor, reason, created_at)`.
   - `curation_reference_merge`: journal recording merged memberships, links, and preferences so post-merge Reference Split (`CUR-15` / `T25`) can deterministically allocate targets/links/preferences to successors.
6. **`curation_entry_target`** & **`curation_rejected_candidate`**:
   - `curation_entry_target`: `(id, entry_id, subposition SMALLINT NOT NULL DEFAULT 1, reference_id, review_state IN ('confirmed', 'auto_linked', 'unresolved', 'ambiguous', 'combined_review', 'excluded'), confidence_reason, intended_edition_note, decided_by, decided_at, revision, UNIQUE (entry_id, subposition))` — supporting both 1-to-1 targets and 1-to-many combined-entry splits (`T21`, `T25`).
   - `curation_rejected_candidate`: durable negative decisions preventing automatic re-linking (`T06`).
7. **`curation_catalog_link`**, **`curation_collection_observation`**, **`curation_fulfillment_event`**, & **`curation_daily_progress`**:
   - `curation_catalog_link`: `(id, reference_id, release_id BIGINT REFERENCES release(id) ON DELETE SET NULL, last_release_public_id UUID NOT NULL, link_origin, compatibility_state, completeness_verified, policy_revision, decided_by, updated_at)`.
   - `curation_collection_observation`: effective state per `(curation_id, edition_id, reference_id)` (`in_library`, `partial`, `missing`, `unavailable`, `unresolved`, `ambiguous`).
   - `curation_fulfillment_event` & `curation_daily_progress`: immutable historical transitions (`acquired`, `lost`, `completed_curation`, `edition_switch`, `mapping_change`, `policy_change`) and daily completion rollups (`CUR-14` / `T12`, `T24`).
8. **`curation_preference`** & **`curation_saved_view`**:
   - `curation_preference`: `(reference_id PRIMARY KEY, preference IN ('neutral', 'wanted', 'ignored'), reason, actor, fulfilled_at, revision, updated_at)`.
   - `curation_saved_view`: per-account saved report filter/column/sort definitions (`account_id`, `public_id`, `name`, `surface`, `definition JSONB`, `created_at`, `updated_at`; `CUR-14` / `T24`, zero credentials stored).
9. **`curation_import_run`** & **`curation_import_row`**: UTF-8/JSONB draft staging, page manifests, diagnostics, and revision-guarded row edits (zero `BYTEA`).
10. **`curation_score_generation`**, **`curation_contribution`**, & **`curation_global_summary`**:
    - Atomic generation table (`building`, `active`, `superseded`, `failed`), per-(generation, curation, reference) contribution table with `edition_target_count` and `score_micros BIGINT`, precomputed `curation_global_summary`, and the **mandatory covering index**:
      ```sql
      CREATE INDEX curation_contribution_selected_rank_idx
          ON curation_contribution (generation_id, curation_id, reference_id)
          INCLUDE (score_micros, eligible_rank, source_id)
          WHERE inclusion_state = 'scored' AND score_micros > 0;
      ```
11. **`curation_reconcile_watermark`** & **`qualification_policy`**: single-row watermark for coalesced `curation_reconcile` jobs + instance default qualification policy row (with previewable overrides for compilations, live albums, soundtracks, box sets, Various Artists, Virtual Releases, editions, and strict completeness; `MATCHING.md`, `CUR-15`).

---

## 4. Detailed stage execution instructions (`S1` through `S9`)

### Stage `S1` · Governing ADRs (`0106`–`0109`) & baseline check
1. Verify `git status --short --branch` (`feat/curations-acclaim-accolades`), highest ADR (`0105`), and highest migration (`0123`).
2. Copy `design/ADR/0000-template.md` to create four complete, placeholder-free ADRs directly in `design/ADR/` (`amends: []`, `supersedes: []`; use `refines` and `related_adrs` only so no existing ADR is modified):
   - `0106-curation-reference-and-collection-model.md` (`cross-component`; `[api, admin-ui, cli]`): Durable `curation_reference` model, 1-to-1 and 1-to-many split targets, reference merge/split, synchronous `ADR-0086`/`ADR-0074` merge repointing, `ADR-0048` deletion unlinking, `ADR-0053`/`ADR-0072` `Partial` coupling, configurable qualification policies, `Wanted`/`Ignored` preferences, and coalesced `curation_reconcile` watermark job.
   - `0107-curation-import-and-url-fetch-policy.md` (`cross-component`; `[api, cli, distribution]`): Public HTTPS single-page and bounded multi-page (`20` pages / `30 MiB`) document fetching with 5-hop DNS-pinned redirect/pagination revalidation (`ADR-0096`, `ADR-0103`), env-only `MELODEE_CURATION_FETCH_*` (`ADR-0073`), ratified pure-Rust crates in `api/Cargo.toml` (`csv`, static HTML parser such as `scraper` or `tl`, Markdown table/list parser, and pure-Rust `.xlsx` reader `calamine` or bounded XML sheet reader — zero JS/browser runtime, zero `BYTEA` in PostgreSQL), scheduled source checks with opt-in trusted thresholds, and portable `curation.schema.json` v1 interchange.
   - `0108-acclaim-scoring-and-generations.md` (`component`; `[api]`): Formula $W \times (10 + 90 / \sqrt{r})$ via pure-Rust 256-bit integer `isqrt` into `BIGINT` `score_micros` ($10^{-6}$), aggregate and micro-list/single-artist default `scoringSuggested: false`, repeat collapse, competition ranking (`1, 2, 2, 4`), atomic score generations with rollback, covering index for `scoreScope=selected`, and count/cohort Accolades.
   - `0109-curation-admin-surface-and-contracts.md` (`cross-component`; `[api, admin-ui, cli]`): Additive `/api/v1/admin/*` routes (`ADR-0016`), capability/scope matrix (`admin_reports` | `admin_catalog` reads, `admin_catalog` writes per `ADR-0102`, `admin_catalog` | `admin_jobs` jobs), OpenAPI + CLI lockstep (`ADR-0031`), `curation` artwork owner kind (`ADR-0100`), Admin UI Curation Detail, Release 37-card grid, analytics/overlap/acquisition planner, and 4-column `Artist,Release,Year,CurationCount` CSV export with formula neutralization.
3. Add `ADR-0106`–`ADR-0109` to `design/ADR/README.md` and verify `python3 scripts/adr.py check --baseline-ref origin/main` passes. Proceed immediately to `S2`.

### Stage `S2` · Domain types, pure `score_micros` math, migrations & import/edition store
1. Add `PublicId` kinds, `JobKind::{CurationImport, CurationReconcile, CurationRefreshCheck}`, and `melodee_domain::acclaim` (`U256` + `isqrt` + `contribution_micros` + competition ranking + 2-decimal/6-decimal formatters + cohort percentile helpers). Verify `cargo test --manifest-path api/Cargo.toml --test domain_layering` and all 10 `expected-acclaim.csv` vectors.
2. Write `api/migrations/0124_curations.sql` (zero `BYTEA`), update `job_kind_known` / `job_schedule` / `job_type_limit` / artwork owner-kind constraints, and register in `api/src/store/migrate.rs`.
3. Implement `api/src/curations/` and `api/src/store/curations/`: portable JSON (`curation.schema.json` round-trip including mixed ranked/`null` bonus rows, MusicBrainz UUIDs, and `targets`), CSV/TSV (BOM, quoted commas/newlines, `review.csv`), Markdown tables/lists, bounded `.xlsx` worksheet selection/parsing (ignoring formulas/macros/external links, zero `BYTEA`), manual drafts, semantic edition diffing, atomic edition publication, atomic score-generation rebuild/rollback, archive, and restore (`T02`, `T03`, `T09`, `T25`).
4. Run `cargo test --manifest-path api/Cargo.toml` and `cargo clippy --manifest-path api/Cargo.toml --all-targets -- -D warnings`. Proceed immediately to `S3`.

### Stage `S3` · Reference resolution, merge/split, catalog hooks, preferences & reconciliation
1. Implement deterministic reference matching (`MATCHING.md`): operator decisions & acyclic redirects first, rejected-candidate protection, `mb_release_group_id` + optional `ADR-0104` mirror enrichment (100% offline-capable), canonical Artist + edition-folded Release (`ADR-0058`, `ADR-0062`) + year/kind matching, discovery-only treatment of aliases/relationships (`ADR-0063`, `ADR-0098`), 1-to-many combined-entry subposition splitting preserving parent rank (`T21`, `T25`), Reference Merge, and journal-backed post-merge Reference Split (`T06`, `T25`).
2. Implement collection status (`in_library`, `partial` coupled to `ADR-0053`/`ADR-0072`, `missing`, `unavailable`, `unresolved`, `ambiguous`), actual vs adjusted completion math (`T14`), configurable instance/scoped qualification policies with impact preview (`CUR-15` / `T25`), `Wanted`/`Ignored` preferences, fulfillment events, and daily progress snapshots (`T08`, `T12`, `T14`, `T24`).
3. Hook `api/src/store/artist_merge.rs` (both `ADR-0086` standalone Release merge and `ADR-0074` Artist merge) to synchronously repoint `curation_catalog_link.release_id = target.id` before hard-deleting `source.id`; verify `ADR-0048` deletion transitions links cleanly to `missing` (`T13`).
4. Hook committed ingestion and catalog mutations to enqueue coalesced `JobKind::CurationReconcile` (`dedupe_key = "curation_reconcile"`), updating `curation_reconcile_watermark`, triggering first-time completion notifications, and proving watched-directory synthetic ingest auto-fulfills `Paper Satellites` (`T12`). Verify `cargo test` & `clippy`, then proceed immediately to `S4`.

### Stage `S4` · Bounded public HTTPS fetch, HTML/template extraction & scheduled refresh
1. Add `MELODEE_CURATION_FETCH_*` env settings (`ENABLED`, `ALLOWED_HOSTS`, `MAX_PAGE_BYTES=5242880`, `MAX_TOTAL_BYTES=31457280`, `MAX_PAGES=20`, `MAX_REDIRECTS=5`, `TIMEOUT_SECS=20`, `RUN_TIMEOUT_SECS=180`, `PER_ORIGIN_CONCURRENCY=2`) in `api/src/config.rs` and expose read-only in system configuration (`ADR-0073`).
2. Build the DNS-pinned, hop-revalidated HTTPS document fetcher (`ADR-0096`, `ADR-0103`), enforcing public-IP checks on every redirect and pagination hop, loop/duplicate-page/gap detection, conditional `If-None-Match` / `If-Modified-Since` refresh headers, and per-host throttling (`T18`, `T23`).
3. Implement declarative templates (DigitalDreamDoor ranked 100 & DMDB chronological + `Top 1000` tier, tested against `examples/ranked.html`, `examples/chronological.html`, and structural analogues), reusable source extraction profiles (`CUR-13`), and generic HTML table/list/repeated-block + pasted-text parsers (`T01`).
4. Implement `CurationImportHandler` and `CurationRefreshCheckHandler` (scheduled checks via `job_schedule`, opt-in `trusted_refresh` with strict size/format/rank-semantics/conflict/delta guardrails falling back to review, and single deduplicated change notification; `T18`, `T19`, `T23`). Verify `cargo test` & `clippy`, then proceed immediately to `S5`.

### Stage `S5` · Admin HTTP contract + CLI parity Slice 1
1. Implement and mount `/api/v1/admin` handlers with capability + automation-scope enforcement (`OPERATIONS.md`, `T17`):
   - `/curation-sources` (`GET`, `POST`, `GET /{id}`, `PATCH /{id}`, schedule & profile configuration)
   - `/curation-imports` (`POST` URL/paste/JSON/CSV/TSV/HTML/Markdown/XLSX, `GET /{id}`, `PATCH /{id}` row edits & combined-entry splits, `POST /{id}/apply`, `POST /{id}/cancel`)
   - `/curations` (`GET`, `POST`, `GET /{id}`, `PATCH /{id}`, `POST /{id}/archive`, `POST /{id}/restore`, `POST /{id}/refresh`, `POST /{id}/duplicate`, `GET /{id}/export` lossless portable v1 JSON)
   - `/curations/{id}/entries` (pre-tab predicate filtering + recounted tab totals, `rankLte`, `tier`, search, sort, snapshot-bound cursor)
   - `/curations/{id}/editions`, `/curations/{id}/editions/compare`, `/curations/{id}/editions/{editionId}/activate`
   - `/curation-references/{id}` (`GET`, `PATCH`, `POST /merge`, `POST /split`, `PUT /preference`, bulk preference preview/apply)
   - `/curation-policies` (`GET`, `POST /preview`, `PUT`)
   - `/reports/curation-missing` (JSON, expanded export, `--artists-only`, and exact 4-column `Artist,Release,Year,CurationCount` CSV matching [`examples/expected-missing.csv`](examples/expected-missing.csv) + spreadsheet formula neutralization).
   - Enable `curation` owner kind on admin artwork upload/delete routes.
2. Add Slice 1 operations to `api/openapi/v1/openapi.json`, run `make contracts`, regenerate `admin-ui` and `cli` bindings, implement matching `melodee admin curation ...` and `melodee admin reports curation-missing` commands in `cli/`, and verify `make contracts-check`, `make -C api prechecks`, and `python3 cli/scripts/do-prechecks.py` (`T07`, `T16`, `T17`, `T25`). Proceed immediately to `S6`.

### Stage `S6` · Admin HTTP contract + CLI parity Slice 2
1. Implement `/api/v1/admin` recognition, analytics, planning, and repair endpoints:
   - `GET /reports/acclaim` (`scoreScope=global|selected` recomputation vs post-rank filtering, `includeBoundaryTies`, cohort Accolades) & `GET /reports/acclaim/{referenceId}` (6-decimal breakdown, generation, scoring vs tracking-only, publisher count, Accolades)
   - `GET /releases/{id}/curations`, `GET /curation-references/{id}/curations` (1 card per active Curation, default 9 + full retrieval for `"View all 37"`, `includeHistorical`), and `GET /artists/{id}/curations`
   - `GET /reports/curations/overview`, `/completion`, `/appearances`, `/missing-artists`, `/by-artist`, `/decade-genre`, `/overlap`, `/sources`, `/progress`
   - `POST /reports/curations/acquisition-plan` (deterministic greedy marginal-benefit budget-$K$ simulator across strategies: highest Acclaim, most covered Curations, most completions, smallest gaps, new Artists, existing Artist discographies, Wanted first; `REPORTS.md`, `T24`)
   - `/reports/curations/views` (`GET`, `POST`, `DELETE /{id}` saved views)
   - `POST /curations/reconcile` & `POST /curations/recalculate` (preview & cancellable job execution).
2. Add Slice 2 operations to `api/openapi/v1/openapi.json`, run `make contracts`, regenerate `admin-ui` and `cli` bindings, implement `melodee admin reports acclaim`, `melodee admin curation explain`, `reconcile`, `recalculate`, and report commands in `cli/`, and verify `make contracts-check`, `make -C api prechecks`, `python3 cli/scripts/do-prechecks.py`, and `python3 admin-ui/scripts/do-prechecks.py` (`T09`–`T11`, `T22`, `T24`). Proceed immediately to `S7`.

### Stage `S7` · Admin UI Part 1 (Navigation, Curations, Curation Detail, Import, Sources & Match Review)
1. Wire authorized routes and overflow-checked navigation (`admin-ui/src/app/navigation.ts`, `router.tsx`, `AppShell.tsx` — preserving all 7 existing top tabs including `API` and sidebar groups including `Storage`; verify `npm --prefix admin-ui run test:overflow`).
2. Build `admin-ui/src/features/curations/`:
   - **Overview & Curations Index** (table/grid, collage/override cover, completion bars, refresh state, create/duplicate/import/archive).
   - **Approved Curation Detail** ([`UI.md`](UI.md), [`mockups/curation-detail-light.png`](mockups/curation-detail-light.png)): 4-cover collage / override artwork, metadata & weight drawer, actual + adjusted completion ring, pre-tab predicate toolbar recounting tab totals (`All releases`, `In library`, `Missing`, `Wanted`), ranked table & cover grid (gold/silver/bronze ONLY for true published ranks 1–3, **2-decimal Acclaim** `982.40`, Wanted bookmark toggle, Ignored reversal confirmation), export modal, edition history/diff/restore, URL-persisted filters, and focus restoration (`T04`, `T14`, `T15`).
   - **Import & Refresh Editor** (URL, CSV/TSV/JSON/HTML/Markdown/XLSX worksheet picker, paste, manual; side-by-side raw evidence, combined-entry split action, diff summary, revision-checked publish; `T01`–`T03`, `T25`).
   - **Sources & Match Review** (schedules, extraction profiles, trusted thresholds, side-by-side candidate review, reference merge & split, impact preview; `T05`, `T06`, `T23`, `T25`).
3. Verify `python3 admin-ui/scripts/do-prechecks.py`, `test:axe`, and `test:overflow`. Proceed immediately to `S8`.

### Stage `S8` · Admin UI Part 2 (Release 37-Card Grid, Missing Reference Detail, Artist View & All Reports/Planner)
1. Extend **Release Detail** with 2-decimal Acclaim, global rank (never `0` when unscored), count/cohort Accolades, and **Featured in N Curations** (3-column responsive cards, first 9 + `"View all 37"` in-place expansion without focus loss, table toggle, filters/sort, historical toggle, deep-link to highlighted entry + Back focus restoration; `T11`).
2. Add **Missing Reference Detail** (`Wanted`/`Ignored`, candidate matching, memberships, fulfillment history) and **Artist Detail** Curation memberships grouped by Release (`T12`).
3. Build **Acclaim Report** (explicit `Score using these Curations` vs `Filter these results`, Top 10 / boundary ties, explanation drawer; `T10`, `T22`), **Consolidated Missing & Wanted Report** (drill-down, bulk preference preview, exact 4-column CSV export; `T07`, `T08`), **Extended Reports** (Overlap Jaccard matrix, Progress & Recent Fulfillment, By Artist, Missing Artists, Decade/Genre heatmap/bars with accessible tables, Source Analysis, Saved Views; `T24`), **Acquisition Planner** (budget $K$ simulator), and **Qualification Policy & Weight Preview Settings** (`T24`, `T25`).
4. Verify `python3 admin-ui/scripts/do-prechecks.py`, `test:axe`, and `test:overflow`. Proceed immediately to `S9`.

### Stage `S9` · End-to-End Qualification (`T01`–`T25`), Scale Benchmark (`T20`), Docs & Full Gates
1. Execute and verify **all 25 acceptance scenarios (`T01`–`T25`)** in [`ACCEPTANCE.md`](ACCEPTANCE.md) across API, CLI, and Playwright Admin UI against a disposable stack (including the live watched-directory synthetic audio drop auto-fulfilling `Paper Satellites` with zero manual commands; `T12`).
2. Execute the disposable synthetic scale benchmark (`OPERATIONS.md` `T20`: ~550k Tracks, 50k Artists, 100k Releases, 1,000 Curations, 500k active entries, 37-card Release, background ingest burst) and backup/restore + derived-data rebuild in bundled and external PostgreSQL modes; record measured latencies and `EXPLAIN (ANALYZE, BUFFERS)` plans under `design/evidence/curations/`.
3. Write operator and user documentation under `docs/` (Curation workflows, `MELODEE_CURATION_FETCH_*`, completion & Acclaim math, qualification policies, API permissions, CLI reference), update `CHANGELOG.md`, `api/CHANGELOG.md`, `cli/CHANGELOG.md`, and `design/STATUS.md` truthfully.
4. Run final repository gates and fix every failure or warning before finishing:
   ```sh
   make contracts-check
   make versions
   python3 scripts/adr.py check --baseline-ref origin/main
   python3 scripts/do-static-extras.py
   make -C api prechecks
   python3 cli/scripts/do-prechecks.py
   python3 admin-ui/scripts/do-prechecks.py
   make check
   ```

---

## 5. Final completion report requirements

When all stages `S1`–`S9` are `VERIFIED`, produce one comprehensive completion report containing:
1. **Branch & commit summary:** `feat/curations-acclaim-accolades` status, commits, and changed-file inventory.
2. **Architectural impact & ADRs:** `ADR-0106`–`ADR-0109` recorded with owner provenance, confirmation that `scripts/adr.py check --baseline-ref origin/main` passed, zero `BYTEA` columns, and zero OpenAPI/CLI drift.
3. **Changelogs & documentation updated:** Exact `Unreleased` entries in `CHANGELOG.md`, `api/CHANGELOG.md`, and `cli/CHANGELOG.md`, plus `docs/` paths added/updated.
4. **Acceptance & benchmark ledger (`T01`–`T25`):** Table mapping every test `T01` through `T25` to its concrete test file/function, command run, and observed pass result, plus measured p50/p95 latencies from `T20`.
5. **Honest residual gaps:** Any environment-specific checks (such as live third-party publisher smoke fetches or production data qualification) explicitly distinguished from disposable synthetic verification.
