---
id: ADR-0093
title: "Contextual inbound review and ingest diagnostics in the Admin UI"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - "api"
  - "admin-ui"
categories:
  - "ui-architecture"
  - "api"
  - "operations"
  - "ingestion"
summary: "The Inbound Storage Browser shows open review counts and reasons per row plus a read-only diagnostics dialog with matching review evidence and latest watcher/ingest state."
date_recorded: "2026-12-16"
date_proposed: "2026-12-16"
date_accepted: "2026-12-16"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-16 session: 'I like both your option a and optional phase 2 suggestion. Proceed to implement. Ensure that documentation is updated.'"
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-16 session: 'I like both your option a and optional phase 2 suggestion. Proceed to implement. Ensure that documentation is updated.'"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - "ADR-0004"
  - "ADR-0005"
  - "ADR-0016"
  - "ADR-0032"
  - "ADR-0033"
  - "ADR-0047"
  - "ADR-0055"
  - "ADR-0089"
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-16. Implementation and verification are tracked in sections 10 and 11; no release tag, publication or production deployment is authorized by this feature record."
---

# ADR 0093 — Contextual inbound review and ingest diagnostics in the Admin UI

## 1. Context and problem statement

The Inbound Storage Browser at `/admin/ingest/inbound` lists one bounded server
directory with name, kind, size and modification time. It does not show whether
a directory or file has an open ingestion review, why a release was not ingested,
or what the watcher last did. The review queue and its queue-wide reason counts
live separately at `/corrections/reviews`, so an operator looking at a stalled
drop folder must correlate the browser path with the queue manually.

Production incident review on 2026-12-16 showed the cost of that gap: a loose
audio file in the drop root made the watcher treat the whole root as one failed
candidate while release subdirectories were never visited, and a starved review
reconciliation batch left stale open reviews unresolved. Operators could only
diagnose this by reading container logs and SQL. The owner requested visual
feedback directly on the inbound browser, including open reviews and the reasons
media files are not processed, using an inspect dialog for each row, and also
asked for the latest ingest job and watcher scan state (the "Phase 2" diagnostic
presentation).

The underlying review list contract also lacks a source path on list rows and
has no path-scoped summary operation. Fetching every review detail in the
browser would be an N+1 query and would not scale to the thousands-of-reviews
backlog.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Inbound browsing stays bounded and server-relative under the storage boundary | [ADR-0004](0004-automatic-ingest.md), [ADR-0047](0047-inbound-sibling-of-volume.md), `adminBrowseInbound` | New diagnostics endpoint uses the same volume/path validation and never exposes host paths |
| Review data requires catalog administration authority | `admin_catalog` capability on `/api/v1/admin/reviews` | Diagnostics require both `admin_storage` and `admin_catalog`; the UI hides review diagnostics without `admin_catalog` |
| Admin UI is API-only and renders no protected content before authorization | [ADR-0032](0032-boundary.md), [ADR-0033](0033-web-stack.md) | All counts/reasons come from the API; the browser performs no filesystem access or local metadata inference |
| Contract changes are additive MINOR operations/optional fields under `/api/v1` | [ADR-0016](0016-ecosystem-versioning.md) | New read-only operation and new schemas; no existing operation or response is narrowed or removed |
| Operators need actionable reasons without losing the evidence workflow | [ADR-0089](0089-review-reconciliation.md), existing review detail and resolution flow | Dialog is read-only and links to `/corrections/reviews/:reviewId` for evidence and explicit resolve/reject actions |
| Watcher/review state is durable and may span jobs and reviews | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md), [ADR-0089](0089-review-reconciliation.md) | Diagnostics expose open reviews, per-directory watcher/job state and the latest watcher scan summary |
| Existing clients must keep working | ADR-0016, contract compatibility guide | New endpoint/schemas are additive; existing `/admin/storage/inbound` and `/admin/reviews` contracts are unchanged |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Client-side join of `/admin/reviews` and inbound entries | No contract change | Review list omits `sourcePath`; file-level reviews need detail calls; N+1 requests for thousands of reviews; no watcher/job scan state | Rejected |
| Extend existing `InboundEntry` with optional review fields and add a dialog query | One request for badges | Couples browse output to review capability; dialog still needs list/detail data; larger mixed response | Rejected; dedicated read-only endpoint keeps browse stable |
| New read-only path-scoped diagnostics endpoint plus inbound badges and a dialog | One summary request per directory; path-scoped detail bounded; capability-gated; additive contract | Requires contract MINOR update, generated consumers, new tests and docs | **Selected** |
| Put resolve/reject actions directly in the dialog | Fewer navigation steps | Duplicates explicit-note evidence workflow and increases accidental-action risk | Not recommended; link to the existing review detail page |
| Show only queue-wide reason counts on Inbound page | Minimal change | Still requires opening every folder and does not answer "why is this directory not processed" | Rejected |

## 4. Decision

Add a read-only, capability-gated diagnostics feature across the API and Admin UI:

1. **API operation.** Add `GET /api/v1/admin/storage/inbound/reviews` with
   query parameters `volume` (required Storage Volume public id), `path`
   (optional relative path), `limit` (1..=200 directory entries), and
   `reviewLimit` (1..=200 matching review items). It requires both
   `admin_storage` and `admin_catalog`. It returns:
   - current path metadata (`kind` directory/file),
   - total and direct open-review counts plus reason counts with missing fields,
   - per-immediate-entry summary (`openReviewCount`, `directOpenReviewCount`,
     `reasonCounts`, and exact-path `ingestState`),
   - a bounded `reviews` list with normalized volume-relative `sourcePath`,
     subject, reason, missing fields, state, generation and creation time, with
     `reviewsTruncated`,
   - exact-path `ingestState` from `auto_ingest_album_state` joined with its last
     job (state, failure class/reason, signature/unchanged flag, timestamps), and
   - `latestScan` for the volume watcher (latest scan job state/failure and
     latest `ingest.auto.scan` audit counts including `rootAudioFilesIgnored`
     when recorded).
2. **Path normalization.** Review `source_path` values are normalized against the
   selected volume's inbound root: absolute `/media/inbound/...` paths and
   relative `complete/...` paths share one volume-relative namespace. Matching
   is component-boundary safe, rejects traversal/unresolvable paths, and never
   returns absolute host paths.
3. **Admin UI.** Add an **Open reviews** column to `/admin/ingest/inbound` showing
   a clickable status pill per row (direct vs descendant counts), a summary strip
   for the current directory, and a read-only dialog opened from each row. The
   dialog shows the reason breakdown with plain-language descriptions and missing
   field chips, affected review rows linking to `/corrections/reviews/:id`, exact
   watcher/ingest state (latest job state/failure reason/unchanged flag) and the
   latest watcher scan summary. Existing browse navigation and Queue ingest
   actions are preserved.
4. **Capability handling.** Accounts without `admin_catalog` continue to browse
   inbound directories but do not receive review diagnostics; the endpoint
   rejects them with 403 and the UI hides the review column/dialog and notes that
   catalog capability is required.
5. **Read-only boundary.** The dialog never resolves, rejects, deletes, ingests
   or moves media. Resolution stays on the existing `/corrections/reviews/:id`
   page. No database migration is required.
6. **Contract.** This is an additive MINOR contract change over the published
   1.12.0 baseline under ADR-0016; existing `/api/v1` operations and schemas are
   unchanged. The new operation and schemas are re-vendored and regenerated for
   all consumers.

## 5. Rationale

A path-scoped read model solves the operator problem without duplicating the
review queue or breaking the storage boundary. The browser requests one summary
per viewed directory (plus one dialog request when opened), so row badges do
not become N+1 detail calls. Returning the latest watcher/job state in the same
response explains the difference between "open review", "failed job", "queued",
and "unchanged terminal-failure skipped by the watcher" — the exact ambiguity
that made the 2026-12-16 incident hard to diagnose. Keeping actions out of the
dialog preserves the audited, evidence-first review workflow and avoids
accidental catalog mutations while browsing storage.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0093-C01 | `GET /api/v1/admin/storage/inbound/reviews` MUST require both `admin_storage` and `admin_catalog`, use the same relative inbound-root validation as `adminBrowseInbound`, and reject absolute paths, traversal and symlink escapes. | V01 |
| ADR-0093-C02 | Review paths MUST be normalized against the selected volume inbound root with component-boundary matching; absolute host paths MUST NOT be returned and unresolvable/foreign paths MUST NOT be attributed to the volume. | V01 |
| ADR-0093-C03 | Summary counts MUST be computed server-side with one bounded request per directory; `reviews` and `entries` MUST be bounded by `reviewLimit` and `limit` and indicate truncation when applicable. | V01 |
| ADR-0093-C04 | The response MUST expose exact-path watcher/ingest state and the volume watcher's latest scan state (including reason/failure and available scan counts) truthfully, using null when unavailable. | V01, V02 |
| ADR-0093-C05 | The Admin UI MUST show review counts/reasons per inbound row, open a read-only dialog from each row, link affected cases to `/corrections/reviews/:id`, and preserve directory navigation and Queue ingest actions. | V02 |
| ADR-0093-C06 | Accounts lacking `admin_catalog` MUST NOT receive review diagnostics; the UI MUST hide the review column/dialog and the endpoint MUST return 403. | V01, V02 |
| ADR-0093-C07 | The dialog MUST NOT resolve, reject, delete, ingest or move media; no schema migration is introduced. | V02 |
| ADR-0093-C08 | The contract change MUST be additive MINOR over 1.12.0 under ADR-0016, with re-vendored copies, regenerated bindings/matrices/catalogs and updated documentation/changelogs. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Operators see which inbound rows have open reviews and why, without leaving the
  browser.
- Watcher and ingest job state is visible beside review evidence, reducing
  reliance on container logs and SQL during incident triage.
- Review evidence stays read-only in the browser; resolution remains deliberate
  and audited.
- The new response shape is reusable by future CLI/admin clients through the
  published contract.

### Negative consequences and risks

- The summary query reads open review rows and watcher state per directory
  request; bounded by the single open queue and directory entry limits, with
  `limit`/`reviewLimit` caps. Large queues may still require checking the Review
  Queue for the complete list (`reviewsTruncated` is reported).
- The response exposes failure/job metadata to administrators with both
  capabilities; it contains no secrets or absolute host paths.
- Contract 1.13.0 requires re-vendoring and regenerating consumers.

### Compatibility and product behavior

Existing `/api/v1/admin/storage/inbound` and review operations are unchanged.
New optional diagnostics are additive under `/api/v1` and require no migration
or client upgrade. Existing clients that ignore unknown fields remain compatible;
clients consuming the new operation must require `admin_storage` and
`admin_catalog`.

## 8. Security, privacy and data integrity

All diagnostics are read-only and capability-gated. The endpoint never accepts or
returns absolute host paths, rejects traversal/symlink escapes through the shared
inbound resolver, and normalizes review paths before display. It exposes only
review metadata and job/scan state; no source bytes, secrets or credentials are
returned. Audit history and evidence remain unchanged.

## 9. Performance, memory and operational implications

The new endpoint performs the same bounded filesystem read as inbound browsing
plus bounded database reads for open review context, per-volume album state and
the latest watcher job/audit. Review lists are capped by `reviewLimit` (max 200);
directory summaries align with `limit` (max 200). The browser uses one summary
request per directory view and one dialog request per selected row, with manual
refresh and optional visibility-aware auto-refresh.

## 10. Implementation, migration and recovery

- API: add review context and watcher-diagnostics store queries, the new handler
  and DTOs, route registration, OpenAPI path/schemas, admin inventory and
  contract regeneration. No migration.
- Admin UI: add endpoint binding/types, inbound review column, summary strip,
  diagnostics dialog, reason descriptions and tests.
- Documentation: update Admin UI administration docs, API admin/versioning docs,
  operations troubleshooting guidance, architecture STATUS and changelogs;
  regenerate website component content.
- Rollback: remove the new route/UI; because the change is additive and has no
  schema migration, reverting the source restores the previous behavior with no
  data loss.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01–C04, C06 | API tests covering capability checks, relative/absolute path normalization, boundary matching, counts/reasons, truncation, watcher/ingest state and invalid paths | Endpoint returns bounded, normalized, capability-gated summaries and diagnostics | Planned |
| V02 | C04–C07 | Admin UI tests covering badge rendering, summary strip, dialog open/close, reason display, empty state and read-only links; existing page tests | UI shows diagnostics and links without mutating media or breaking navigation | Planned |
| V03 | C08 | `make contracts-generate`, `make contracts-check`, versions/release-version checks, OpenAPI/contract tests and component gates | Contract 1.13.0 additive diff, regenerated consumers, all gates pass | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0004](0004-automatic-ingest.md) | Inbound drop and ingestion boundary reused by diagnostics |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive MINOR contract classification |
| Related | [ADR-0032](0032-boundary.md), [ADR-0033](0033-web-stack.md) | Admin UI remains API-only, static and authorization-gated |
| Related | [ADR-0047](0047-inbound-sibling-of-volume.md) | Inbound root is the sibling of the volume mount |
| Related | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Watcher scan state and bounded scanning |
| Related | [ADR-0089](0089-review-reconciliation.md) | Open review reconciliation and review evidence lifecycle |
| Requirement | `admin-ui/docs/administration.md`, `api/docs/admin-api.md` | Operator and API documentation updated with the feature |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-16 | Proposed and Accepted | Project owner | Owner reviewed the Option A + optional Phase 2 proposal and instructed: "I like both your option a and optional phase 2 suggestion. Proceed to implement. Ensure that documentation is updated." |

The owner selected the architecture directly; the agent transcribed the instruction
and implemented the supporting analysis. This feature record does not authorize a
release tag, image publication or production deployment.

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. This is a new decision recorded from a direct
owner instruction on 2026-12-16. Implementation and verification are tracked in
sections 10 and 11; no unresolved architecture questions remain for this scope.
