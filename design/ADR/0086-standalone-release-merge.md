---
id: ADR-0086
title: "Standalone administrative Release merge"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - catalog
  - admin
  - identity
  - data-retention
summary: "Administrators can review and merge one Release into another, moving Track memberships with the established conflict rules while preserving the target's metadata and every Track's artist credits, including when main Artists differ."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner-approved implementation plan for the 2026-12-14 card, curation and Release merge request: release merge must move track associations and must allow releases with different release artists."
status_authority: "Project owner"
status_reference: "Owner approval of the stated implementation plan on 2026-12-14."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0102
refines:
  - ADR-0074
related_adrs:
  - ADR-0007
  - ADR-0016
  - ADR-0048
  - ADR-0058
  - ADR-0080
legacy_ids: []
qualification: "Accepted and implemented with migration 0105, preview fingerprint, report history, API and Admin UI; database-backed verification remains pending in this environment."
---

# ADR 0086 — Standalone administrative Release merge

## 1. Context and problem statement

ADR-0074 established quality-aware Release-pair merging only as part of an Artist merge. Administrators also need to merge two Releases directly, including Releases whose main Artists differ, without merging the Artists or rewriting Track artist credits.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Target survives with its own identity | Owner direction | Target metadata is not rewritten |
| Different release artists are allowed | Owner direction | Track credits are preserved rather than reassigned |
| Move Track memberships | Owner direction | ADR-0074 membership rules are reused |
| No redirects and no undo | ADR-0048 and ADR-0074 | Source Release is hard-deleted after a report |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Change only the source Release main Artist | Small change | Leaves duplicate Releases and memberships | Rejected |
| Force Track credits to the target main Artist | Simple ownership model | Destroys valid different-artist credits | Rejected |
| Let source metadata overwrite target metadata | Source detail survives | Target identity becomes unstable | Rejected |
| Reuse ADR-0074 Release-pair consolidation | Consistent with established merge | Requires exposing shared helpers | Selected |

## 4. Decision

A standalone Release merge is available from a Release. The first dialog chooses a target. A second dialog previews both Releases and the source memberships and is the only place where Confirm appears. The preview returns a fingerprint of the reviewed state; Confirm must return the same fingerprint, and a changed state is rejected without writes. Confirm uses the same Track consolidation rules as ADR-0074. The transaction saves a report with the source identity and membership snapshot, actor, reason and counts; a Release merges history reads it after the source row is gone. Track credits remain unchanged unless a normal Track merge requires combining credits. The target main Artist is retained even when it differs from the source main Artist. The source Release is hard-deleted only after state, credits, artwork and references that can be transferred have moved.

## 5. Rationale

This preserves user state and Track identity while giving administrators a direct way to remove duplicate Release identities. It avoids treating a Release's main Artist as the owner of every Track credit.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0086-C01 | The target Release MUST survive and the source MUST NOT redirect. | V01 |
| ADR-0086-C02 | A different source main Artist MUST be allowed without reassigning Track credits. | V02 |
| ADR-0086-C03 | Preview MUST NOT write; only confirm MAY write. | V03 |
| ADR-0086-C04 | The merge MUST require `admin_catalog` and recent interactive authentication. | V04 |
| ADR-0086-C05 | Confirm MUST reject a preview fingerprint that no longer matches current Releases or memberships. | V05 |
| ADR-0086-C06 | The merge transaction MUST save a report that remains readable after the source Release is deleted. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

Duplicate Release identities can be removed without changing Track artist attribution.

### Negative consequences and risks

The source Release identity is lost and existing source URLs stop resolving. Auditors must use the report and operation audit.

### Compatibility and product behavior

New administrative operations are additive. Release metadata and Track credits outside the explicit merge are unchanged.

## 8. Security, privacy and data integrity

Preview returns catalogue data already readable with `admin_catalog`. It is non-mutating and does not require recent authentication; the merge does. No credential or media payload is stored in the report.

## 9. Performance, memory and operational implications

The merge is bounded to one Release and its memberships in one transaction. A Release with an over-limit Track count is refused rather than partially merged.

## 10. Implementation, migration and recovery

The implementation reuses ADR-0074 membership consolidation and deletion helpers through administrative endpoints. There is no split or undo. The work report records migration and rollback expectations.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | Release merge review and audit checks | Source disappears; target survives | Pending integration evidence |
| V02 | C02 | Review with differing main Artists | Track credits retain their Artists | Pending integration evidence |
| V03 | C03 | UI and API review | Preview performs reads only; Confirm writes | Pending evidence |
| V04 | C04 | API authorization tests | Stale and unauthorized calls are refused | Pending evidence |
| V05 | C05 | Preview fingerprint code review and UI flow | Changed state returns a conflict without writes | Pending database evidence |
| V06 | C06 | Report persistence review and history endpoint | Report survives source deletion | Pending database evidence |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical catalogue identity |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive API contract |
| Related | [ADR-0048](0048-administrative-catalog-deletion.md) | Hard deletion discipline |
| Refines | [ADR-0074](0074-artist-merge-with-release-mapping.md) | Release-pair consolidation rules |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Accepted | Project owner | Approved implementation plan for this request |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Undo or redirect behavior would require a new decision.
