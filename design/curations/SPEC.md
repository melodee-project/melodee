# Technical specification

This is a proposed design for the Melodee monorepo. The Rust API owns all durable decisions and calculations. Use the existing PostgreSQL database, workers, schedules, storage abstractions, authorization checks and report conventions. The Admin UI and CLI consume the native API. No dependency on a new service or an AI runtime.

## Flow

```mermaid
flowchart TD
    A[URL or local input] --> B[Import job]
    B --> C[Draft and evidence]
    C --> D{Review}
    D -->|Correct| C
    D -->|Publish| E[Active edition]
    E --> F[Resolve reference Releases]
    F --> G[Acclaim contributions]
    F --> H[Collection status]
    I[Catalog changes] --> H
    H --> J[Reports and cards]
    G --> J
    H --> K[Fulfillment history]
```

Preview resolves candidate references ahead of publication. The active view reads a consistent publication. Catalog changes that alter identity re-enter reference resolution as well as status evaluation.

## Logical data model

The following names describe responsibilities. Map onto existing schema conventions after inspecting migrations. Keep stable opaque public identities, scoped permissions, auditable revisions and UTC instants. Do not reuse a canonical Release ID as a reference ID.

| Entity | Essential facts and constraints |
|---|---|
| Source | Display name, publisher key, provenance, canonical origin, trust, source weight, default extraction profile and archive state |
| Curation | Source, stable key, name, classification, ordering, ranking policy, scope, visibility, inclusion, weight, active edition pointer, state and revision |
| Edition | Parent, external key, dates, curator, criteria, URL, digest, parser revision, expected size, counts, partial flag and immutable publication evidence |
| Entry | Unique edition and positive source position, optional published rank, tie/tier, printed identity and year, raw excerpt, page locator, exclusions and revision trail |
| Entry target | Entry to one reference in Core (or multiple references with subposition in Extended), candidate evidence, review state, intended edition requirement and audited resolution. Keep rejected candidates separately. |
| Reference Release | Stable key, preferred Artist credit, title, optional original year and kind, verified provider identifiers, disambiguation, redirects and revision. No playback. |
| Catalog link | Reference, nullable canonical `release_id` (`ON DELETE SET NULL`), `last_release_public_id` (UUID), compatibility, evidence, verification state, policy revision and validity. Prevent stale catalog pointers. |
| Collection observation | Requirement, effective state, qualifying link, cause, version, evidence flags, observed time. Keep current and meaningful transitions. |
| Preference | Instance and reference, neutral/Wanted/Ignored, reason, actor, revision and fulfillment history |
| Import run | Source snapshot, progress, parser and digest, draft revision, diagnostics, page manifest, idempotency, job and prior edition |
| Contribution | Generation, reference, Curation, chosen entry, eligible rank, `edition_target_count`, effective weights, profile, `score_micros` (`BIGINT`, $10^{-6}$ point units) and inclusion/exclusion reason. At most one effective row per pair. |
| Read model | Active generation, scope key, summary per reference, rank, counts, completion totals and timestamps. Derived, rebuildable. |
| History | Activation, policy, mapping, score profile, completion, fulfillment and preference events with cause and actor. Use existing audit and reporting patterns. |

Physical file bodies, images and raw binary uploads stay in managed storage if retained. **No `BYTEA` or binary columns may exist in any PostgreSQL curation table (`D15`).** `POST /curation-imports` parses uploaded CSV/TSV/JSON/HTML (and Extended XLSX) streams into normalized UTF-8 draft rows in one bounded pass, using `/var/lib/melodee` scratch only when temporary local staging is unavoidable. Curator cover overrides MUST extend the existing `artwork` storage subsystem (`ADR-0100`, `ADR-0101`) with a `curation` artwork owner kind rather than custom binary or image columns. Prefer bounded extracted evidence over indefinite copies. Entry source facts are immutable on publication. A correction attaches a resolution decision or creates a new edition. Historical views can identify their mapping and policy versions.

## Invariants

- One active edition per active Curation, and it belongs to that Curation. Draft and archived lists contribute nothing. Keep edition identity separate from the music album's issuing edition.
- Source position is unique within the edition. Rank can repeat or be absent. Preserve raw rank labels separately. Do not impose uniqueness by title or year.
- A target can have several candidate matches but only one effective reference and qualification outcome per version. A reference can occur in many Curations. Confirmed duplicate targets in one list cannot inflate the standard denominator or points.
- Merging a catalog Release follows the survivor and rechecks requirements. Because standalone Release merge (`ADR-0086`) and Artist-merge release consolidation (`ADR-0074`) **hard-delete** the merged-away `release` row (`cleanup: deleted`) and record `source_public_id -> target_release_id` in `release_merge`, the Release merge transaction in `api/src/store/artist_merge.rs` MUST synchronously repoint `curation_catalog_link.release_id` to `target.id` (deduplicating overlapping links) before deleting `source.id`, while `last_release_public_id` also allows `reconcile` to distinguish a `release_merge` survivor from a true `ADR-0048` deletion. Deleting a canonical Release (`ADR-0048`) unlinks it (`release_id = NULL` with no merge survivor) without cascading to references, edition history or Wanted. Retain the minimum audit evidence allowed by existing deletion policy. No dangling link may mark an album available.
- Read paths authorize before computing totals or caching. No private membership may affect another viewer's rank, counts, exports or suggestions.
- Visible counts, score explanations and rows share one input snapshot. An old coherent result may be served with a recalculation flag while a replacement builds.

## Publication and concurrency

1. Validate expected draft revision, source revisions, access and semantic digest. Store the immutable candidate and its decision set. Key repeat requests to actor, operation, target, revision and request fingerprint. Reusing a key with different content is a conflict.
2. Build affected target mappings and per-Curation contributions off the current read path. Recompute totals for the union of prior and new references. Re-evaluate global rank where any score moved, including displaced peers. Apply catalog changes since the snapshot or restart the build on conflict.
3. Atomically switch the active edition and coherent read generation only after all checks pass. Record the publication audit and durable refresh intent in the same transaction. Concurrent writers with stale revisions receive a conflict and a new diff. A failed build leaves the previous generation available.
4. Notify readers and invalidate caches scoped by authorization, active editions, weights, score profile, mapping, policy and holdings versions. Keep old snapshots until cursor expiry and rollback requirements permit cleanup. A generation rollback must not discard intervening catalog facts.

## Ingestion integration and recovery

Use existing durable jobs with the repository's transaction-aware enqueue or equivalent durable change record. An ingestion commit must never wait on remote extraction or scoring. **Coalesce catalog/ingest triggers into a single deduplicated background job (`dedupe_key = 'curation_reconcile'`) advancing a monotonic catalog/audit watermark** so large 150–500-album auto-ingest bursts do not enqueue per-Release curation jobs or contend with ingest workers. Workers coalesce keys, read current authoritative state, record processed revisions and ignore duplicate or stale events. Retry transient failures with bounded backoff, cancellation, lease recovery and operator-visible terminal reasons. A full or scoped reconciliation repairs omissions without new scores, notifications or history for unchanged facts.

| Change | Invalidate or recompute |
|---|---|
| Ingest, re-drop, evidence change or loss of playable media | Matching candidates, linked target status, completion, Wanted fulfillment and availability filters |
| Catalog merge, deletion, split or identity correction | Affected links, reference evidence, cards, ownership and any changed reference memberships |
| Curation revision, activation or archive | Old and new memberships, contribution set, affected totals, rank, gaps and completion |
| Score profile, Source weight or scoring toggle | Applicable contributions, rankings, explanations and Accolades. Preserve independent ownership. |
| Preference or ownership policy | Eligibility, adjusted metrics and fulfillment. Preserve Acclaim. |

At the first successful transition to complete, record completion once per edition and transition. A notification includes cause and any count of affected Curations. Deduplicate by event and subject. Record whether a change came from ingestion, source edits, matching or policy. Never fabricate earlier collection history.

## Query and migration plan

Index active edition by parent, entries by edition/rank/position, effective targets in both directions, verified external identities, links by catalog ID, preferences by scope and reference, current requirements by state and Curation, and contribution summaries by descending `score_micros` and stable key. **Add a covering index on active contributions `(curation_id, reference_id) INCLUDE (score_micros, eligible_rank, source_id)`** so ad-hoc `scoreScope=selected` competition ranking (`RANK() OVER (ORDER BY SUM(score_micros) DESC)`) over 20 Curations at 500,000 entries aggregates via index-only scans without heap fetches before post-rank filtering. Reuse existing searchable Artist/Release normalization. Bulk-load thumbnails and card summaries. Avoid a query per row and never compute all combinations of Curation subsets.

Use additive migrations. Exercise fresh installation and existing database upgrade in managed and external PostgreSQL modes. An empty feature must have zero effect on catalog, ingest and playback. Bootstrap with empty Curations and schedule reconciliation after first activation. Make backfills resumable. Support a read-only or feature-disabled recovery state while preserving source history. Test restoring a backup and rebuilding derived data. Follow existing retention and schema rollback policy before removing any data.
