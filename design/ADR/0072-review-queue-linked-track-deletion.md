---
id: ADR-0072
title: "Review-queue bulk deletion with linked Track evidence"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - catalog
  - admin
  - corrections
  - data-retention
summary: "Open review cases may be selected in bulk and deleted; a case linked to a committed Track also deletes that Track through the ADR-0048 cascade, reducing its Release memberships so the derived completeness report reflects the loss."
date_recorded: "2026-12-12"
date_proposed: "2026-12-12"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0102
refines:
  - ADR-0048
  - ADR-0053
related_adrs:
  - ADR-0016
  - ADR-0052
  - ADR-0056
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-12. Implemented with migration 0103, the bulk-delete API, Admin UI multi-select, CLI `admin catalog reviews-delete` and integration tests for linked/unlinked Track deletion, idempotent replay and derived Release incompleteness."
---

# ADR 0072 — Review-queue bulk deletion with linked Track evidence

## 1. Context and problem statement

The review queue had no way to remove a case from the queue, and no way to act
on the canonical Track that a case concerns. An open review normally represents a
source that could not be published, so no Track exists. Some cases (variant
conflicts, quarantine failures, and reviews recorded after a Track commit) do
concern a committed Track, but the review row carried only a free-text subject and
a source path. There was no durable link, so an administrator could neither
identify nor delete the offending Track from the queue.

Deleting a Track reduces committed Release memberships. ADR-0053 deliberately
defines Release incompleteness as a derived comparison between the persisted
source observation and committed memberships; there is no mutable "complete"
flag. A queue deletion must not invent one.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Administrators may delete any Track with explicit cascades | [ADR-0048](0048-administrative-catalog-deletion.md) | Reuse the ordered deletion and storage cleanup |
| Release incompleteness is derived, not a flag | [ADR-0053](0053-release-completeness-report.md) | Deleting memberships is the correct signal |
| Review cases are evidence and are audited | existing `ingestion_review` lifecycle | Close as `rejected`, never silently drop |
| Destructive actions need explicit scope and recent authentication | existing route policy | Interactive-only via recent-auth gate |
| Additive `/api/v1` contract | [ADR-0016](0016-ecosystem-versioning.md) | One new operation, no redefinition |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Delete the review row only | Simple | Leaves the offending Track; loses evidence | Rejected |
| Parse `"track N: Title"` to find a Track | No schema change | Ambiguous with additions, multi-disc and duplicate titles | Rejected |
| Add nullable `track_id`/`release_id` and link when known | Durable, auditable, no guessing | Existing rows cannot be backfilled reliably | Selected |
| Require the operator to open each Track page | No new operation | Slow and inconsistent for a large queue | Rejected |

## 4. Decision

1. Migration 0103 adds nullable `track_id` and `release_id` to
   `ingestion_review`, both `ON DELETE SET NULL`, plus partial indexes.
2. When the ingestion pipeline commits a Track for the same operation,
   generation and source path as an open review, it links that review to the
   Track and its Release. Linking is best-effort and never fails ingestion.
3. `POST /api/v1/admin/reviews/bulk-delete` accepts 1–100 review public ids and
   an optional `deleteTracks` flag (default `true`). For each open case with a
   linked Track, the Track is deleted through the ADR-0048 deletion cascade and
   storage cleanup. The review is then closed as `rejected` with an
   `operations_audit` entry; the row remains as evidence.
4. After a linked Track deletion, the API reports any Release whose persisted
   observation now exceeds committed memberships. No completeness flag is
   written. A Release without an observation is not claimed incomplete.
5. The Admin UI adds multi-select checkboxes and a destructive confirmation that
   states the Track deletion and the derived Release consequence.

The owner accepted this queue-to-catalog deletion semantics on 2026-12-12.

## 5. Rationale

A nullable link is the only reliable association available without guessing from
free text. Deleting through the existing cascade preserves every invariant of
ADR-0048, including shared Track and storage handling. Closing the review as
`rejected` keeps the queue truthful and auditable instead of destroying evidence.
The derived completeness signal requires no new state and cannot go stale.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0072-C01 | A review MUST NOT be linked by parsing its subject text | code review; migration |
| ADR-0072-C02 | A linked Track deletion MUST use the ADR-0048 cascade and storage cleanup | V01 |
| ADR-0072-C03 | A removed case MUST be retained as `rejected` with an audit row | V02 |
| ADR-0072-C04 | Release incompleteness MUST remain derived from the persisted observation | V01 |
| ADR-0072-C05 | The bulk operation MUST be interactive and require recent authentication | route policy review; V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Operators can clean a large queue and remove the offending Track in one action.
- The Release appears in the completeness report after the membership loss.
- Existing review history is retained.

### Negative consequences and risks

- Existing unlinked rows cannot delete a Track; the UI says "Not linked".
- The operation is not atomic across Track deletion and review closure; a retry
  is idempotent because the Track link becomes NULL and the review remains open.
- Deleting a Track is irreversible, as already accepted by ADR-0048.

### Compatibility and product behavior

Additive operation and additive optional response fields. The existing
`DELETE /api/v1/admin/tracks/{track_id}` semantics are unchanged.

## 8. Security, privacy and data integrity

Requires `admin_catalog` plus recent interactive authentication; no automation
scope delegates the destructive bulk action. The request is bounded to 100 ids,
every id is parsed as a Review public id, and the audit notes the actor and
target. Deleting a Track removes listener state exactly as the existing catalog
deletion does. Storage bytes are removed only when no surviving row references
the path.

## 9. Performance, memory and operational implications

Each selected case performs one link read, one optional Track deletion and one
review closure. The 100-id bound keeps the request bounded. The new partial
indexes support the open queue and the reason/source lookups. The completeness
check reads the latest observation and a membership count for the affected
Release.

## 10. Implementation, migration and recovery

- Migration 0103 and the migrate registry entry.
- `store::review::{link_open_to_track, open_track_link, close_deleted_audited,
  release_incomplete}`.
- Pipeline linking after `commit_track`.
- `POST /api/v1/admin/reviews/bulk-delete` handler and route policy.
- Admin UI `DataTable` multi-select and `ReviewsPage` confirmation.
- Recovery: a re-run is safe because closed cases are skipped and a deleted
  Track link is NULL.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0072-C02, C04 | `review_bulk_delete_removes_linked_track_and_reports_incomplete_release` | Track 404, queue empty, Release reported incomplete | Passed |
| V02 | ADR-0072-C03 | same test plus `operations_audit` query review | review state `rejected` with `review.delete` audit | Passed |
| V03 | ADR-0072-C05 | `contract_api` inventory/scopes; route policy | operation is interactive-only by recent-auth gate | Passed |
| V04 | ADR-0072-C01 | code review | no subject parsing in the link path | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0048](0048-administrative-catalog-deletion.md) | Adds a queue entry point to the accepted deletion cascade |
| Refines | [ADR-0053](0053-release-completeness-report.md) | Uses the derived completeness signal after deletion |
| Related | [ADR-0052](0052-membership-variant-conflict-review.md) | Review cases that can concern an existing Track |
| Related | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Auto-resolution closes legacy conflict cases |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive contract operation |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-12 | Proposed | Coding agent | Owner objective: select review items and delete them with the Track and Release consequence |
| 2026-12-12 | Accepted | Project owner | Owner instruction: all ADRs are approved. |

## 14. As-built reconstruction and outstanding decisions

Not a reconstruction. The owner accepted deleting a linked canonical Track by
default on 2026-12-12. Whether an unlinked case should ever attempt a Track
lookup remains a product follow-up, not an acceptance gap.
