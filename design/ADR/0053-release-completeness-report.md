---
id: ADR-0053
title: "Release completeness is a persisted observation and a Reports view"
status: Accepted
record_kind: decision
scope: "cross-component"
components:
  - "api"
  - "admin-ui"
categories:
  - "reporting"
  - "ingestion"
  - "catalog"
summary: "Ingestion persists the observed track count per source under its resolved release (source_observation); the Admin UI Reports section exposes a completeness view of releases whose committed memberships fall short of the latest observation or that carry open review cases."
date_recorded: "2026-12-07"
date_proposed: "2026-12-07"
date_accepted: "2026-12-07"
date_rejected: null
date_superseded: null
decision_authority: "project owner"
decision_reference: "Owner instruction in the 2026-12-07 engineering session: 'permanent completeness view under Reports in admin ui', following the CSV of incomplete releases and the merge-on-re-drop expectation."
status_authority: "project owner"
status_reference: "Owner instruction in the 2026-12-07 engineering session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - "ADR-0004"
  - "ADR-0051"
  - "ADR-0052"
legacy_ids: []
qualification: "Implemented in api (migration 0089, pipeline observation persistence, reports endpoint) and admin-ui (Reports completeness page); one-time production backfill runs the same observation recording for legacy drops."
---

# ADR 0053 — Release completeness is a persisted observation and a Reports view

## 1. Context and problem statement

A release row records only what was committed; nothing records how many tracks
a source intended. During the 2026-12-07 migration, releases ended up short
for three distinct reasons (whacked invalid audio, incomplete copies, held
variant conflicts) and the catalog could not say so. The point-in-time CSV
answered "who is short today", but the owner asked for a permanent view:
"permanent completeness view under Reports in admin ui", combined with the
expectation that a later drop of the same release merges in place and
completes it.

Reporting is designed into every applicable subsystem (DECISIONS D35, D37),
and ingestion must capture necessary coverage facts at ingest time rather than
reconstruct them from logs. The missing fact is the observed track count per
source, linked to its resolved release.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Statistics/reporting captured at real ingestion, not reconstructed from logs | [api/design/DECISIONS.md](../../api/design/DECISIONS.md) D35 | The pipeline persists the observed count when it runs |
| Reporting is a first-class authorized capability | DECISIONS D37 | The view is an admin-reports endpoint with the existing report capability |
| Never store binary objects in the database | [AGENTS.md](../../AGENTS.md) | Only counts, paths and identifiers are persisted |
| Additive contract under `/api/v1` | [ADR-0016](0016-ecosystem-versioning.md) | New MINOR report operation; re-vendor and regenerate bindings in one commit |
| Held tracks are not published | [ADR-0052](0052-membership-variant-conflict-review.md), [ADR-0004](0004-automatic-ingest.md) | Completeness compares committed memberships against the observed intended count |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Filesystem walk at query time | No schema change | API would need the drop tree; consumed sources lose their intended count; slow and unbounded | Rejected |
| Flag on `release` | Trivial UI | Operational state on a catalog row; goes stale; no intended-count source | Rejected |
| Per-operation counters only | Fits existing tables | Historical operations lack the link to releases and sources; cannot answer "who is short" for the migration backlog | Rejected |
| Persisted per-source observation linked to the resolved release | Durable fact captured at ingest; backfillable once for legacy drops; simple query | One new table and one new endpoint | Selected |

## 4. Decision

1. Migration 0089 adds `source_observation` (unique `source_path`, nullable
   `release_id` with `ON DELETE CASCADE`, `observed_track_count`,
   `observed_at`). The cascade follows the administrative-deletion policy of
   [ADR-0048](0048-administrative-catalog-deletion.md): observations are
   operational evidence, not catalog data, so they leave with their release.
2. The ingestion pipeline upserts the observation (source path as the API sees
   it, observed track count) when an operation runs, and links the resolved
   release when it resolves one.
3. A new admin-reports operation `GET /api/v1/admin/reports/completeness`
   lists releases whose committed memberships are fewer than the latest
   observation for their source, or that carry open review cases naming that
   source, with committed/observed/missing/open-review counts and CSV export
   like the other report operations.
4. The Admin UI renders it under Reports as the completeness view.
5. A one-time operator backfill records observations for legacy drop
   directories still on disk (release resolved by title/artist/year), so the
   migration backlog is visible immediately. Backfilled rows are observations,
   not fabricated operations.

Unchanged: release identity, membership semantics, review lifecycle, the
merge-on-re-drop behavior (a later drop upserts the observation and commits
the delta into the same release).

## 5. Rationale

The owner needs a durable answer to "which releases are short and by how
many", and the merge expectation makes the observation a living fact: a
re-release updates it and completes the release. Persisting at ingest honors
D35; the one-time backfill covers history without fabricating operation rows.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0053-C01 | The pipeline MUST upsert the observed track count for its source and MUST link the resolved release when one is resolved. | V01 |
| ADR-0053-C02 | The completeness view MUST list exactly the releases with open review cases on their source or committed < latest observed count, and MUST NOT list complete releases. | V02 |
| ADR-0053-C03 | No binary object, no media content and no catalog-row mutation is stored or performed by this path. | V03 |
| ADR-0053-C04 | The endpoint is behind the existing administrative reports capability and supports CSV export. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- "Who is short, and by how many" becomes a query and an Admin UI view.
- The merge-on-re-drop flow updates the same fact, so completeness converges.
- The one-time backfill makes the current migration backlog visible at once.

### Negative consequences and risks

- Legacy observations depend on name parsing for the release link; ambiguous
  directories are skipped and counted in the backfill report, never guessed.
- Sources whose directories were deleted and were never observed keep no
  intended count; the view simply does not claim completeness for them.

### Compatibility and product behavior

MINOR additive under `/api/v1`: one new administrative operation and schema.
All consumers re-vendor the artifact and regenerate bindings in the same
commit. No published operation changes; rollback is a binary rollback plus
the additive table remaining unused.

## 8. Security, privacy and data integrity

The endpoint requires the existing administrative reports capability. Only
counts, identifiers and source paths are persisted; no secrets, no media. The
backfill writes observed facts and never mutates catalog rows.

## 9. Performance, memory and operational implications

One upsert and one indexed update per ingestion run; the report query is
bounded by releases with observations and uses existing indexes. CSV export
reuses the report CSV helper. The backfill is a single operator run with a
reported skip count.

## 10. Implementation, migration and recovery

- `api/migrations/0089_source_observation.sql`: the new table.
- `api/src/store/reporting.rs`: `record_source_observation`,
  `set_observation_release`, `completeness_page`.
- `api/src/ingest/pipeline.rs`: upsert + release link.
- `api/src/http/api/reports.rs` + `api/openapi/v1/openapi.json`: the new
  operation; `make contracts-generate` re-vendors and regenerates bindings.
- `admin-ui/src/features/reports/ReportCompletenessPage.tsx` + router/nav.
- One-time backfill operator script records legacy observations.
- Rollback: revert the binary; the additive table is inert for older versions.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | `api/tests/ingest.rs` pipeline test asserts the observation row and release link after a run | Row present with correct count and release | Planned (this change) |
| V02 | C02 | Integration test seeding an incomplete release and a complete one | Only the incomplete one is listed | Planned (this change) |
| V03 | C03 | Schema review: counts/paths only; no BYTEA | Pass | Executed with migration review |
| V04 | C04 | `api/tests/api_v1.rs` or contract test: 401/403 without capability, 200 with | Pass | Planned (this change) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| related | [ADR-0004](0004-automatic-ingest.md) | Automatic ingestion commits accepted evidence only |
| related | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | The gate decides when a source runs; this record persists what it intended |
| related | [ADR-0052](0052-membership-variant-conflict-review.md) | Held tracks keep releases short until resolved; the view surfaces them |
| requirement | [api/design/DECISIONS.md](../../api/design/DECISIONS.md) D35, D37 | Reporting by design and first-class authorized reporting |

## 13. Decision authority and lifecycle history

The owner requested the permanent completeness view under Reports after the
CSV of incomplete releases and described the merge-on-re-drop expectation.
That direct instruction authorizes this decision; the agent authored the
record.

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-07 | Proposed | engineering agent | Authored from the migration backlog analysis |
| 2026-12-07 | Accepted | project owner | Owner instruction in the 2026-12-07 session |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Outstanding: production backfill run and
verification after deploy; no other unresolved questions.