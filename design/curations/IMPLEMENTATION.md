# Delivery plan and decision checklist

This package is ready for product and engineering review. It does not grant release or deployment authority. Work within the single `melodee-project/melodee` repository. Before implementing, inspect the current revision, applicable contributor instructions, design documents and authoritative API. Record the actual baseline and preserve existing changes.

## Existing decisions to respect

| Governing context | Implication |
|---|---|
| [Canonical catalog](https://github.com/melodee-project/melodee/blob/main/design/ADR/0007-canonical-catalog.md), [edition folding](https://github.com/melodee-project/melodee/blob/main/design/ADR/0062-extended-release-edition-folding.md) | Resolve to canonical music identity and leave Track membership intact. |
| [Artist relationships](https://github.com/melodee-project/melodee/blob/main/design/ADR/0063-artist-relationships.md), [Release aliases](https://github.com/melodee-project/melodee/blob/main/design/ADR/0098-release-aliases-are-discovery-metadata.md) | Respect discovery-only metadata. Do not assume all relationship functionality is already installed. |
| [Automatic ingest](https://github.com/melodee-project/melodee/blob/main/design/ADR/0004-automatic-ingest.md), [Release completeness](https://github.com/melodee-project/melodee/blob/main/design/ADR/0053-release-completeness-report.md) | Preserve watcher behavior. Reuse existing observations. Distinguish missing albums from short albums. |
| [Release merge](https://github.com/melodee-project/melodee/blob/main/design/ADR/0086-standalone-release-merge.md), [catalog deletion](https://github.com/melodee-project/melodee/blob/main/design/ADR/0048-administrative-catalog-deletion.md) | Release merge (`ADR-0086`, `ADR-0074`) hard-deletes the source `release` row; synchronously repoint `curation_catalog_link` in the merge transaction and retain `last_release_public_id` while unlinking true `ADR-0048` deletions cleanly. |
| [Read-only config](https://github.com/melodee-project/melodee/blob/main/design/ADR/0073-read-only-configuration-and-doctor.md), [step-up boundary](https://github.com/melodee-project/melodee/blob/main/design/ADR/0102-catalog-curation-without-recent-auth-step-up.md) | Keep global URL-fetch network limits/allowlists environment-only (`MELODEE_CURATION_FETCH_*`); allow `admin_reports` or `admin_catalog` for reads and `admin_catalog` (no 5-min step-up) for curation mutations. |
| [Reporting](https://github.com/melodee-project/melodee/blob/main/design/ADR/0014-reporting-by-design.md), [API-only CLI](https://github.com/melodee-project/melodee/blob/main/design/ADR/0024-api-only.md) | Record transitions at the source. Use one implementation of calculations. |
| [External PostgreSQL](https://github.com/melodee-project/melodee/blob/main/design/ADR/0044-external-postgresql.md), [local MusicBrainz mirror](https://github.com/melodee-project/melodee/blob/main/design/ADR/0104-local-musicbrainz-postgresql-mirror.md) | Accommodate both database deployment modes and optional enrichment. |
| [Artwork decisions](https://github.com/melodee-project/melodee/blob/main/design/ADR/0100-artwork-discovery-and-replacement.md), [redirect safety](https://github.com/melodee-project/melodee/blob/main/design/ADR/0103-bounded-revalidated-redirects-for-manual-artwork-url-fetch.md) | Reuse applicable safeguards and artwork boundaries with a dedicated document policy. |

## Decisions to ratify

Use the [canonical governance policy](https://github.com/melodee-project/melodee/blob/main/design/ADR/README.md) and [template](https://github.com/melodee-project/melodee/blob/main/design/ADR/0000-template.md). Record architectural decisions directly in `design/ADR/` with the next available global IDs, update the one index and link those records from the specifications. Use Proposed until acceptance is actually recorded. No IDs are reserved in this archive.

| Topic | Proposed starting point | Evidence to review |
|---|---|---|
| Reference and ownership | Durable reference, 1-to-1 Core target mapping (1-to-many split in Extended), synchronous `ADR-0086` merge repointing, `ADR-0053`/`ADR-0072` Partial coupling | Merge, delete, unknown year, remaster and compilation examples |
| Import, parsers and provenance | Single-page public HTTPS in Core (multi-page in Extended `CUR-13`), ratified pure-Rust HTML/CSV crates, env-only `MELODEE_CURATION_FETCH_*`, no `BYTEA`, no AI dependency | Two different publisher structures, trust boundary and rollback |
| Scoring | $10 + 90 / \sqrt{r}$ via pure-Rust scaled integer `isqrt` into `BIGINT` `score_micros` ($10^{-6}$), tracking-only aggregate/micro-list default, competition ranks | Weight sensitivity, narrow-scope inflation, ties and evidence breakdowns |
| Reporting and publication | API-owned facts, covering index on active contributions, generation switch, stable four-column export | Large-library benchmark, stale snapshot and repair tests |
| Permissions and compatibility | `admin_reports` or `admin_catalog` for reads, `admin_catalog` for writes, slice-by-slice OpenAPI + CLI lockstep (`ADR-0031`) | Capability/scope matrix, denial tests, generated-client compatibility |
| Product tuning | Coalesced `curation_reconcile` watermark job, initial retention, capacity limits, scheduled cadence and ownership overrides | Ingest-burst overhead, operational budget, representative holdings and review effort |

## Delivery sequence

1. **Baseline and decisions.** Inventory existing matching, authority, jobs, coverage, storage, UI patterns and report APIs. Resolve naming conflicts with current editorial catalog tools. Confirm decisions above. Turn the examples into automated tests.
2. **First vertical workflow.** Implement reference, edition and decision persistence, manual/CSV/JSON preview, browse detail, missing report and CLI export. Demonstrate four gaps from a ten-entry list without placeholder catalog rows.
3. **Real sources.** Add direct URL and clipboard ingestion, HTML and text parsing, safety controls, diffs, review queue, idempotent activation and history. Prove the ranked and chronological cases including failure recovery.
4. **Library lifecycle.** Integrate ingestion, repair, corrections, merge, delete, policies, Wanted, Ignored and transitions. Exercise actual watcher-triggered fulfillment. A manual reconciliation alone is insufficient.
5. **Recognition and experience.** Add contribution and rank calculation, scope selector, explainability, Accolades, full Curation detail, Release cards, Artist links and core reports, exports, visual regression and CLI parity.
6. **Core qualification.** Run all Core scenarios in [Acceptance](ACCEPTANCE.md), benchmark, exercise restore, publish operator documentation within the repository and identify any untested conditions.
7. **Extended delivery.** Scheduled trust, notifications, portable enhancements, secondary analytics, saved views, collection optimization, policy controls and optional distinctions. Qualify separately. Future research is outside both completion claims.

## Per-change engineering checklist

- Follow the applicable branch and change process. Use additive migrations and tested upgrade/restore paths. No real media or production data is required for fixture tests.
- For contract work, classify compatibility under [ADR-0016](https://github.com/melodee-project/melodee/blob/main/design/ADR/0016-ecosystem-versioning.md). Never add unimplemented stub routes to `api/openapi/v1/openapi.json` upfront (`ADR-0031` CLI operation-coverage gate and `admin-ui` `contract:check` will fail): update the authoritative artifact slice-by-slice, run `make contracts`, regenerate bindings, wire matching CLI commands and land byte-identical vendored contracts in the same change. Avoid hand edits to generated files.
- Update root, API and CLI changelogs under Unreleased where applicable. Cover operator setup, troubleshooting, source access policies, collection math, score help, API permissions and CLI examples in the appropriate user documentation. Preserve existing release/version procedures.
- Validate relevant component tests and full required gates. Current references include `make contracts-check`, `make versions`, `make check` and `make check-ci`. Recheck the working tree's component instructions including the API precheck and ADR validation. Record unfiltered verdicts and actual coverage gaps.
- Report separately what was implemented, independently verified and operationally qualified. Record commit/tree, database mode, test inputs and command outputs. Never treat this archive's document checks as product acceptance.
