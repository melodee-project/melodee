---
id: ADR-0063
title: "Artist relationships and relationship-aware Artist discovery"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - catalog
  - identity
  - search
  - ui
summary: "Model factual Artist-to-Artist relationships separately from canonical Artist identity, aliases, redirects and credits, enabling deterministic bounded 1-hop relationship-aware Artist search without collapsing distinct musical entities."
date_recorded: "2026-12-10"
date_proposed: "2026-12-10"
date_accepted: "2026-12-10"
date_rejected: null
date_superseded: null
decision_authority: "owner (Steven)"
decision_reference: "Owner approval of ADR-0063 with targeted corrections in the 2026-12-10 planning session (full-date NULLS NOT DISTINCT uniqueness with calendar-date validation, deterministic bounded 1-hop search expansion from rank 0..2 seeds, explicit listener-search alias scope allowlist, explicit verification-state conflict matrix, and API-only relationship bulk import)"
status_authority: "owner (Steven)"
status_reference: "Owner instruction authorizing acceptance of ADR-0063 in the 2026-12-10 planning session"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0007
related_adrs:
  - ADR-0007
  - ADR-0011
  - ADR-0016
  - ADR-0048
  - ADR-0058
legacy_ids: []
qualification: "Accepted by owner 2026-12-10. Phase 1 duplicate-artist operational tooling and read-only production diagnostics proceed first; Phase 2 (schema, Rust API, contracts, lifecycle integration) and Phase 3 (relationship-aware search, Admin UI, API bulk import, initial verified relationship population) remain pending separate continuation authorization after Phase 1 review."
---

# ADR 0063 — Artist relationships and relationship-aware Artist discovery

## 1. Context and problem statement

Melodee's canonical catalog ([ADR-0007](0007-canonical-catalog.md)) models `artist`, `artist_alias` (alternate names for the same identity), `artist_redirect` (merged duplicate identities), and `release.main_artist_id` / `release_credit` / `track_artist_credit` (participation in specific Releases and Tracks). It currently has **no Artist-to-Artist relationship model**.

During production duplicate-artist analysis (2026-12-10, 47,159 active Artists and 531,812 Tracks), a recurring editorial tension appeared: a single musician frequently participates in multiple distinct musical entities (for example, *Colin Hay*, *Colin Hay Band*, and *Men at Work*; *Bob Marley* and *Bob Marley & The Wailers*; *Nick Cave* and *Nick Cave & the Bad Seeds*; *Prince* and *Prince And The Revolution*). Without a first-class Artist Relationship concept, operators face a false dichotomy:

- **Merge them**, destroying distinct discographies, artwork, metadata, and listener state (`artist_favorite`, `artist_rating`, `artist_dislike`, `artist_pin`, listening statistics); or
- **Keep them separate with no link**, leaving listeners unable to discover *Men at Work* when searching for *Colin Hay* (or vice versa).

Furthermore, duplicate-artist reduction tooling needs an authoritative, database-backed signal to **protect** distinct related Artists from accidental merges (including transitive merges) without blocking genuine spelling, punctuation, or name-inversion deduplication.

Affected components and boundaries: `api` (PostgreSQL schema, domain model, store, Artist search across native `/api/v1/search` and OpenSubsonic/Jellyfin compatibility layers, Artist merge/retirement/deletion, OpenAPI `/api/v1` contract), `admin-ui` (Artist administration page and API client bindings), and `cli` (vendored OpenAPI contract parity).

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Canonical Artist represents a distinct musical entity, not necessarily a distinct human being | Owner architectural direction (2026-12-10) | Entities like Colin Hay, Colin Hay Band, and Men at Work MUST retain separate canonical Artist IDs, discographies, artwork, metadata, and listener state |
| Separate identity equivalence from Artist-to-Artist relationships | [ADR-0007](0007-canonical-catalog.md); owner direction (2026-12-10) | Relationships MUST complement, never replace, `artist_alias`, `artist_redirect`, `release_credit`, and `track_artist_credit` |
| Deterministic, bounded 1-hop relationship-aware Artist search | Owner direction (2026-12-10) | Searching `Colin Hay` returns `Colin Hay`, `Colin Hay Band`, and `Men at Work`; searching `Men at Work` discovers `Colin Hay` via inverse membership |
| Verified-only search influence; no external runtime dependency | Owner direction (2026-12-10); [ADR-0008](0008-headless-services-and-storage-boundary.md) | Only `verified` relationships affect listener search; PostgreSQL-only, zero runtime Internet, AI, or graph-DB dependencies |
| Protected-relationship merge guard and lifecycle integrity | Owner direction (2026-12-10); [ADR-0007](0007-canonical-catalog.md); [ADR-0048](0048-administrative-catalog-deletion.md) | Verified relationships block merges between the two entities; genuine merges transfer/deduplicate relationships with explicit verification-state conflict rules; deletion/retirement preserve referential integrity |
| Backward-compatible `/api/v1` contract | [ADR-0016](0016-ecosystem-versioning.md); [contract-compatibility.md](../../api/docs/contract-compatibility.md) | New relationship endpoints are additive (`MINOR`); existing search response schemas remain unchanged |
| Self-hosted simplicity and production performance (~47k Artists, ~530k Tracks) | Owner direction (2026-12-10); [ADR-0008](0008-headless-services-and-storage-boundary.md) | Normalized relational tables and targeted partial B-tree indexes in PostgreSQL; bounded 1-hop expansion |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| A. Merge solo Artists and backing bands / projects via `artist_alias` | No new tables; search finds everything under one Artist | Destroys distinct discographies, artwork, metadata, and listener state; violates canonical entity principle | Rejected by owner direction |
| B. Store duplicate forward + inverse rows for every relationship | Simpler one-direction SQL lookup | Doubles storage, risks drift/asymmetry on edit or delete, complicates uniqueness constraints | Rejected: store once, derive inverse navigation |
| C. External graph database or external search engine (Neo4j / Meilisearch) | Rich graph traversal | Adds operational services, violates self-hosted PostgreSQL-only architecture, unnecessary for 1-hop bounded discovery | Rejected by owner direction |
| D. Include algorithmic `similar_artist` recommendations in the same table | Single table for all "related" concepts | Conflates verifiable biographical/editorial facts with subjective/algorithmic recommendations; pollutes deterministic search | Rejected: out of scope; recommendations are a separate concern |
| E. Normalized PostgreSQL `artist_relationship` + `artist_relationship_evidence` with single-row storage, explicit verification, and centralized deterministic 1-hop search | Clean separation from identity/aliases/credits; zero extra services; protects merges; deterministic bounded search across native and compat clients | Requires migration, store/API/Admin UI work, and search query refactoring | Selected (Accepted 2026-12-10) |

## 4. Decision

Accepted by the owner on 2026-12-10:

### 4.1 Fundamental architectural principle

A canonical Artist represents a distinct musical entity, not necessarily a distinct human being. A person may participate in multiple musical entities, each with its own canonical Artist identity, discography, artwork, metadata, and listener state. Artist Relationships represent factual associations between independently retained canonical Artists and are strictly distinct from `artist_alias` (alternate names for one identity), `artist_redirect` (merged duplicate identities), and `release_credit` / `track_artist_credit` (participation in specific musical content).

### 4.2 Initial relationship types, directionality, and inverse semantics

Every relationship is stored **once** as a directed edge `(source_artist_id, target_artist_id, relationship_type)` except symmetric relationships, which canonicalize `source_artist_id < target_artist_id` via a `CHECK` constraint so inverse duplicates are structurally impossible.

| `relationship_type` | Directionality | Forward label (`source → target`) | Inverse label (`target → source`) | Meaning |
|---|---|---|---|---|
| `member_of` | Directed | Member of *(or Former member of when ended)* | Has member *(or Former member)* | Musician is or was a member of a musical entity (e.g., `Colin Hay → Men at Work`) |
| `founder_of` | Directed | Founded | Founded by | Artist founded a musical entity |
| `leader_of` | Directed | Leads *(or Led)* | Led by | Artist leads or led a musical entity |
| `contributor_to` | Directed | Contributor to | Has contributor | Artist contributes to another musical entity |
| `collaborates_with` | **Symmetric** (`source < target`) | Collaborates with | Collaborates with | Established ongoing collaborative relationship |
| `side_project_of` | Directed | Side project of | Has side project | Distinct musical entity is a side project of another Artist |
| `backing_band_of` | Directed | Backing band for | Backed by | Distinct musical entity serves as another Artist's backing band (e.g., `Colin Hay Band → Colin Hay`) |
| `successor_of` | Directed | Successor of | Predecessor of | Distinct musical entity succeeds another musical entity |

- Former membership is represented via optional end-date/ended metadata on `member_of` (and `leader_of` / `backing_band_of`), **not** via a separate relationship type.
- Algorithmic `similar_artist` relationships are excluded.
- Historical renames of the *same* musical entity remain `artist_alias` records, not `artist_relationship` records.

### 4.3 Persistence, full partial-date uniqueness, calendar validation, and provenance

- **`artist_relationship`**: stores `id`, `public_id` (UUID), `source_artist_id`, `target_artist_id`, `relationship_type`, optional partial start/end period (`start_year`, `start_month`, `start_day`, `end_year`, `end_month`, `end_day`, plus `ended BOOLEAN NOT NULL DEFAULT FALSE`), `verification_status` (`unverified`, `verified`, `rejected`), `verified_by`, `verified_at`, `notes`, `created_at`, and `updated_at`.
  - **Unknown end date semantics**: An unknown end date (`end_year IS NULL`) does **not** by itself assert current membership; `ended` may be `TRUE` even when exact end dates are unknown, and transitioning a relationship from current to former or refining incomplete dates updates the existing relationship record in place rather than creating a duplicate.
  - **Full-date uniqueness with PostgreSQL `NULLS NOT DISTINCT`**: A unique index on `(source_artist_id, target_artist_id, relationship_type, start_year, start_month, start_day, end_year, end_month, end_day) NULLS NOT DISTINCT` accounts for all supported date components (allowing two distinct membership periods within the same calendar year) while excluding the mutable `ended` flag from period identity and preventing duplicate undated records.
  - **Calendar-date validation**: Database constraints and domain validation MUST enforce valid calendar dates whenever complete date components are provided (including leap-year rules and invalid month/day combinations such as February 30 or April 31), valid date ordering (`end >= start` when both sides have known components), non-self (`source_artist_id <> target_artist_id`), valid `relationship_type`, and canonical ordering (`source_artist_id < target_artist_id`) for `collaborates_with`.
- **`artist_relationship_evidence`**: normalized child table (`id`, `relationship_id`, `source_kind` in `('admin', 'phase1_candidate_import', 'musicbrainz', 'discogs', 'other')`, `source_ref`, `evidence_summary`, `confidence`, `recorded_by`, `created_at`) allowing multiple independent evidence sources per relationship without losing administrative provenance when future enrichment runs.

### 4.4 Verification, conflict resolution, and metadata enrichment rules

- Only relationships with `verification_status = 'verified'` participate in listener-facing Artist search and merge protection.
- Automated enrichment (future Phase 4) MAY attach `artist_relationship_evidence` or create `unverified` candidates, MUST NOT overwrite `verified` or `rejected` administrative decisions, and MUST NOT be required at runtime for Artist search.
- Name similarity or AI assertions MUST NOT automatically transition a relationship to `verified`.
- **Verification-state conflict resolution** (when deduplicating equivalent relationships during a genuine duplicate Artist merge):
  - `verified` + `unverified` → retain `verified` and combine evidence.
  - `rejected` + `unverified` → retain `rejected` and combine evidence.
  - `verified` + `verified` → retain `verified` and combine evidence.
  - `rejected` + `rejected` → retain `rejected` and combine evidence.
  - `verified` + `rejected` → **reject automatic resolution**; require explicit administrative resolution. An administrative rejection MUST never be silently overridden.

### 4.5 Deterministic relationship-aware Artist search and alias allowlist

- Implemented centrally in `api/src/store/query.rs` and shared by Native `/api/v1/search`, OpenSubsonic `/rest/search3.view`, and Jellyfin `MusicArtist` search.
- **Explicit listener-search alias scope allowlist**: `artist_alias` matching in listener Artist search uses an explicit allowlist of canonical-identity alias scopes (`'ingestion'`, `'canonical'`, `'historical'`, `'editorial'`, `'musicbrainz'`) rather than blindly matching all current and future scopes. Ambiguous aliases shared by multiple active Artists within an allowed scope are not arbitrarily collapsed to one Artist.
- **Deterministic ranking tiers** (deduplicated per canonical `artist.id` by `MIN(rank)`):
  1. `rank 0`: Exact canonical `artist.name_key` match.
  2. `rank 1`: Exact allowlisted `artist_alias.name_key` match (non-retired Artist).
  3. `rank 2`: Direct `artist.name_key` prefix match.
  4. `rank 3`: Direct `artist.name_key` substring match (existing short-query guard).
  5. `rank 4`: Direct 1-hop `verified` `artist_relationship` match derived **only** from `rank 0..2` seeds.
- **Deterministic expansion bounds** (applying to relationship expansion only — never truncating ordinary direct Artist search results):
  - Maximum relationship expansion depth: **1** (no recursive traversal).
  - Maximum seed Artists: **20**, deduplicated by canonical Artist ID and ordered deterministically by `(best_rank ASC, name_key COLLATE "C" ASC, public_id ASC)` before applying `LIMIT 20` so exact canonical and exact alias matches cannot be displaced by weaker prefix matches.
  - Maximum related Artists per seed: **25**, ordered deterministically by `(name_key COLLATE "C" ASC, public_id ASC)` per seed (`ROW_NUMBER() OVER (PARTITION BY seed_id ORDER BY ...)`).
  - Maximum unique relationship-only results per query: **50**, after deduplicating across seeds and excluding all existing direct hits (`rank 0..3`), ordered deterministically by `(name_key COLLATE "C" ASC, public_id ASC)`.
- Retired Artists are never returned as search results and never act as relationship expansion seeds. Each returned Artist retains its own canonical `public_id`, display name, artwork, discography, and listener state; discographies are never aggregated. Existing search response schemas remain unchanged.

### 4.6 Lifecycle integration (Merge, Retirement, Deletion, Ingestion, Release Folding)

- **Genuine duplicate merge**: Transfers incoming/outgoing `artist_relationship` rows from loser to winner, re-canonicalizes `collaborates_with` ordering (`source < target`), deduplicates equivalent periods while combining `artist_relationship_evidence` under the explicit §4.4 verification-state conflict matrix, and rejects any transfer that would create a self-reference.
- **Protected relationship merge guard**: If a `verified` `artist_relationship` exists between Artist A and Artist B (directly, or indirectly across a proposed merge cluster), merging A and B MUST be rejected.
- **Artist deletion ([ADR-0048](0048-administrative-catalog-deletion.md))**: `delete_artist` removes `artist_relationship` (and cascaded `artist_relationship_evidence`) touching the deleted Artist without modifying the related Artist's releases, artwork, metadata, or listener state.
- **Ingestion**: Unchanged. `artist_relationship` is never consulted as an ingestion alias.
- **Release folding ([ADR-0058](0058-release-edition-folding.md))**: Unchanged. `artist_relationship` never authorizes cross-Artist release folding.

### 4.7 Administrative management, API contract, and bulk import

- Additive `/api/v1` endpoints (`MINOR` under [ADR-0016](0016-ecosystem-versioning.md)):
  - Read: `GET /api/v1/artists/{artist_id}/relationships` (verified relationships for listeners).
  - Admin mutations (catalog-admin authorization + `operations_audit`): `GET/POST /api/v1/admin/artists/{artist_id}/relationships`, `PATCH/DELETE /api/v1/admin/artist-relationships/{relationship_id}`.
- Admin UI: adds a **Relationships** tab/section to `admin-ui/src/features/catalog/ArtistDetailPage.tsx` following the existing Mantine design system and light/dark themes, with human-readable directional labels, artist search to add, verify/reject/edit/remove actions, and provenance display.
- Bulk import: `scripts/ops/import-artist-relationships.py` imports reviewed Phase 1 candidates **exclusively through the authenticated Melodee Admin API** (no direct-DB bypass), reusing centralized API validation, authorization, redirect resolution, duplicate detection, and audit logging.

## 5. Rationale

Storing relationships once in a normalized PostgreSQL table with `NULLS NOT DISTINCT` full-date uniqueness and an evidence child table keeps Melodee self-contained (PostgreSQL + Rust API + React Admin UI), prevents inverse duplication and silent date fabrication by construction, and cleanly separates multi-source provenance from verified editorial facts. Centralizing deterministic bounded 1-hop search in `api/src/store/query.rs` ensures Native, OpenSubsonic, and Jellyfin clients all gain relationship-aware discovery (solving *Colin Hay* ↔ *Colin Hay Band* ↔ *Men at Work*) without breaking any client wire schema or requiring client-side changes. Routing bulk imports strictly through the Admin API guarantees a single validation, authorization, and audit path.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0063-C01 | Canonical Artists linked by an `artist_relationship` MUST retain independent canonical IDs, releases, artwork, metadata, and listener state; relationships MUST NOT merge entities or aggregate discographies. | V01 |
| ADR-0063-C02 | `artist_relationship` MUST prohibit self-references, invalid relationship types, invalid calendar dates (including leap-year and month/day checks), invalid date ranges, duplicate periods across all supported date components (`NULLS NOT DISTINCT` excluding `ended`), and duplicate inverse representations of symmetric relationships (`collaborates_with` MUST enforce `source_artist_id < target_artist_id`). | V02 |
| ADR-0063-C03 | Only `verified` relationships MUST influence listener-facing Artist search; `unverified` and `rejected` relationships MUST NOT appear in listener search results. Listener alias search MUST use an explicit canonical-identity scope allowlist and MUST NOT arbitrarily resolve ambiguous aliases. | V03 |
| ADR-0063-C04 | Relationship-aware Artist search MUST be strictly 1-hop, deterministic (explicit `ORDER BY` before every `LIMIT`), bounded (max 20 seeds from rank `0..2`, max 25 related per seed, max 50 unique relationship-only results excluding direct hits, without truncating direct hits), deduplicated by canonical Artist ID, and exclude retired Artists. | V04 |
| ADR-0063-C05 | A `verified` `artist_relationship` between two Artists MUST block merging those two Artists; genuine duplicate merges MUST transfer and deduplicate relationships and evidence under the explicit verification-state conflict matrix (rejecting `verified` vs `rejected` conflicts) without creating self-references. | V05 |
| ADR-0063-C06 | `artist_relationship` MUST NOT act as an ingestion alias and MUST NOT authorize cross-Artist release folding. | V06 |
| ADR-0063-C07 | Removing an `artist_relationship` or deleting a related Artist MUST NOT alter the surviving Artist's releases, artwork, metadata, or listener state. | V07 |
| ADR-0063-C08 | Administrative relationship mutations (including reviewed bulk imports, which MUST use the authenticated Admin API) MUST require catalog-admin authorization and write an `operations_audit` record; automated enrichment MUST NOT overwrite `verified` or `rejected` administrative decisions. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Solves solo-artist / backing-band / band-member discovery cleanly without corrupting canonical identities.
- Protects genuine musical entities from accidental or transitive merges.
- Improves Artist search across Native API, Admin UI, OpenSubsonic (`search3`), and Jellyfin clients simultaneously with zero client-side schema changes.
- Establishes a clean foundation for Phase 4 metadata enrichment and client band-member timelines.

### Negative consequences and risks

- Adds two tables, partial indexes, and additive `/api/v1` endpoints to maintain and re-vendor across consumers.
- Search queries perform an additional deterministic, bounded 1-hop join against `artist_relationship` (mitigated by partial indexes `WHERE verification_status = 'verified'` on both `(source_artist_id)` and `(target_artist_id)`).
- Existing `SearchCursor` rank space expands from `0..2` to `0..4` (opaque per-session cursor; deterministic ordering preserved).

### Compatibility and product behavior

- **API contracts ([ADR-0016](0016-ecosystem-versioning.md))**: New relationship endpoints are `MINOR` additions under `/api/v1`. Existing search endpoints return the same `Artist` / `searchResult3` / Jellyfin `MusicArtist` schemas; returning 1-hop verified related Artists at `rank 4` and allowlisted exact aliases at `rank 1` are owner-authorized behavioral enhancements recorded in this ADR.
- **Existing clients**: MeloAmp, Melodee Android, CLI, and OpenSubsonic/Jellyfin clients benefit automatically from relationship-aware search without schema changes.

## 8. Security, privacy and data integrity

- Relationship read access follows existing catalog read authorization; unverified and rejected relationships are visible only to catalog administrators.
- Relationship create/edit/verify/reject/delete and bulk imports require catalog-admin authorization (tested in `tests/security.rs`) and emit `operations_audit` entries.
- Data integrity is enforced at the database layer via foreign keys, calendar-aware `CHECK` constraints, `NULLS NOT DISTINCT` partial-date unique indexes, and explicit merge/deletion handling. No credentials, PII, or binary objects are involved.

## 9. Performance, memory and operational implications

- Target production baseline: ~47,159 active Artists and ~531,812 Tracks on external PostgreSQL 18.
- Partial covering indexes on `artist_relationship (source_artist_id, target_artist_id) WHERE verification_status = 'verified'` and `(target_artist_id, source_artist_id) WHERE verification_status = 'verified'` keep 1-hop expansion an index lookup over at most 20 deterministically ordered `rank 0..2` seeds.
- Per-seed (25) and global relationship-only (50) caps bound worst-case fan-out without truncating direct Artist matches.
- Pre- and post-change search latency benchmarks against a 47k-artist fixture are mandatory before claiming Phase 3 completion.

## 10. Implementation, migration and recovery

- Sequencing:
  - **Phase 1**: Operator duplicate-artist detection, read-only production diagnostics (all 5 reports), and safe merge tooling (`scripts/ops/`).
  - **Phase 2**: Forward-only migration `0097_artist_relationships.sql`, Rust domain types, store operations, `/api/v1` OpenAPI + contract re-vendoring, audit/authz, merge/deletion/orphan integration, and Phase 1 tooling updates.
  - **Phase 3**: Centralized deterministic relationship-aware search (Native + OpenSubsonic + Jellyfin), Admin UI Relationships tab on `ArtistDetailPage.tsx`, Admin-API bulk-import tool (`scripts/ops/import-artist-relationships.py`), initial reviewed relationship population, 47k-artist performance benchmarks, and Colin Hay / Colin Hay Band / Men at Work E2E acceptance test.
- Rollback/recovery: forward-only schema migration per repository policy; relationship rows can be deleted or marked `rejected` without touching any Artist, Release, Track, or listener state.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0063-C01 | Colin Hay / Colin Hay Band / Men at Work E2E acceptance test | All three retain distinct canonical IDs, artwork, releases, and listener state | Planned (Phase 3) |
| V02 | ADR-0063-C02 | PostgreSQL constraint tests (self-ref, invalid type, leap-year/Feb-30 calendar dates, same-year multi-period uniqueness, `NULLS NOT DISTINCT`, symmetric ordering) | Database rejects all invalid inserts; permits multiple distinct periods within one year | Planned (Phase 2) |
| V03 | ADR-0063-C03 | Search integration test with `verified`, `unverified`, `rejected` relationships and allowlisted vs non-allowlisted / ambiguous aliases | Only `verified` relationships and allowlisted aliases match; ambiguous aliases not collapsed | Planned (Phase 3) |
| V04 | ADR-0063-C04 | Search tests for deterministic ranking (`0..4`), high-fan-out seeds, competing prefix matches, inverse discovery (`Men at Work` → `Colin Hay`), pagination, deduplication, retired exclusion, and 2-hop non-recursion | Deterministic order, bounded expansion without truncating direct hits, no duplicates, no retired artists, no 2-hop leaks | Planned (Phase 3) |
| V05 | ADR-0063-C05 | Merge integration tests: protected merge rejection + genuine duplicate merge (`Hay, Colin` → `Colin Hay`) + `verified`/`rejected` conflict rejection | Verified relationship blocks merge; genuine merge transfers/dedups relationships + evidence; `verified` vs `rejected` conflict rejected | Planned (Phase 2) |
| V06 | ADR-0063-C06 | Ingest and release-fold tests with verified relationships present | Ingest does not resolve via relationship; release fold does not fold across related Artists | Planned (Phase 2) |
| V07 | ADR-0063-C07 | Relationship delete and `delete_artist` integration tests | Surviving Artist's releases, artwork, metadata, and listener state remain intact | Planned (Phase 2) |
| V08 | ADR-0063-C08 | `tests/security.rs` authorization tests, API bulk-import tests, audit log assertions, and enrichment overwrite test | Unauthorized callers get 403; mutations and bulk imports write `operations_audit`; verified/rejected status preserved | Planned (Phases 2–3) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0007](0007-canonical-catalog.md) | Extends the canonical Artist model with explicit Artist-to-Artist relationships without altering canonical identity, alias, redirect, or credit semantics |
| Related | [ADR-0011](0011-query-and-user-state.md) | Preserves independent canonical listener state per Artist |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Governs `MINOR` additive `/api/v1` contract additions and consumer re-vendoring |
| Related | [ADR-0048](0048-administrative-catalog-deletion.md) | `delete_artist` cleans up `artist_relationship` rows touching the deleted Artist |
| Related | [ADR-0058](0058-release-edition-folding.md) | Confirms release folding stays strictly within one canonical `main_artist_id` |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-10 | Proposed | Coding agent (at owner request) | Drafted per owner direction of 2026-12-10 ("Duplicate Artist Reduction and Artist Relationship Architecture") |
| 2026-12-10 | Accepted | owner (Steven) | Owner review and explicit acceptance with targeted corrections in the 2026-12-10 planning session |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. All design questions raised during proposal review were resolved by the owner on 2026-12-10. Phase 2 and Phase 3 implementation await explicit continuation authorization following review of Phase 1 production diagnostic reports.
