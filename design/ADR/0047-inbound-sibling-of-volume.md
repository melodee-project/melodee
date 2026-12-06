---
id: ADR-0047
title: "Inbound drop root is a sibling of the volume mount"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - infrastructure
  - admin-ui
categories:
  - storage
  - ingestion
  - deployment
summary: "The auto-ingest inbound root is the sibling of the storage volume mount (/media/inbound next to /media/library), not a directory inside the library volume; the host inbound path is an independent mount and never lives inside the library filesystem."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction, 2026-12-06 (deployment conversation): the inbound directory nested inside the library root is nonsense; the library root must contain only Melodee-managed storage and the incoming directory must be an independent drop."
status_authority: "Project owner"
status_reference: "Same direct owner instruction, 2026-12-06."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0004
related_adrs:
  - ADR-0002
  - ADR-0046
legacy_ids: []
qualification: "Implemented in API 1.3.1 (resolve_inbound_root, admin inbound browse, Compose bind, storage probe). Qualified by the live CMA deployment and the API unit suites; real-library ingestion proceeds per design/SETUP-SERVER.md."
---

# ADR 0047 — Inbound drop root is a sibling of the volume mount

## 1. Context and problem statement

The auto-ingest contract ([ADR-0004](0004-automatic-ingest.md)) rooted the
inbound tree at `<volume root>/inbound`. In a deployment whose library root is
the operator's permanent NAS directory, that contract forces an `inbound`
mountpoint inside the library filesystem, and an unprivileged container's
Docker daemon cannot create nested bind destinations on NFS, so the directory
must be pre-created by the operator. The owner directed that the library root
contain only Melodee-managed storage and that the incoming drop be an
independent directory.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
| --- | --- | --- |
| Library root contains only managed storage | Owner instruction 2026-12-06 | No inbound directory inside the volume |
| Drop is an independent mount | Owner instruction 2026-12-06 | Inbound bound at a sibling path |
| Unprivileged CT + NFS | Deployment constraint | No nested bind destination on the volume filesystem |
| One authoritative inbound root | [ADR-0004](0004-automatic-ingest.md) | Single sibling resolution shared by scan, consume and browse |

## 3. Alternatives considered

The owner selected the direction directly (front matter); alternatives record
why they were not retained.

| Alternative | Advantages | Disadvantages and risks | Disposition |
| --- | --- | --- | --- |
| Keep `<volume root>/inbound` | No product change | Operator-visible directory inside the library; pre-created mountpoint on NFS | Rejected by owner |
| Host-side bind of the incoming share into the library tree | No code change | Drop contents visible inside the library root | Rejected |
| Sibling inbound mount | Clean separation; no nested destination | Contract change; image republish | Selected |

## 4. Decision

1. The Compose topology binds `MELODEE_INBOUND_PATH` at `/media/inbound`, a
   sibling of the `/media/library` volume mount.
2. `resolve_inbound_root` resolves the inbound root as the sibling of the
   volume root's parent and refuses symlinked or escaping roots; the browse,
   enqueue, scan and consume paths share that one resolution.
3. The host library path and inbound path must remain disjoint (existing
   overlap validation enforces this).
4. The watcher drop directory remains inbound-relative (`incoming` by
   default); it is no longer nested inside the library filesystem.

## 5. Rationale

The library volume is operator-owned permanent storage; the drop is operator
writable input. Keeping them as sibling mounts matches how operators actually
move completed releases and removes the NFS nested-destination workaround.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
| --- | --- | --- |
| ADR-0047-C01 | The inbound root MUST NOT live inside the volume root. | V01 |
| ADR-0047-C02 | A symlinked inbound root MUST be refused. | V02 |
| ADR-0047-C03 | Browse, enqueue, scan and consume MUST resolve the same sibling root. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- The library root contains only `objects/`, `.staging` and the identity
  marker.
- No pre-created mountpoint inside the library filesystem on NFS.

### Negative consequences and risks

- Existing installations must move their inbound bind; the container path
  changed.

### Compatibility and product behavior

- Wire contracts unchanged; the admin inbound browse returns the same
  relative paths.

## 8. Security, privacy and data integrity

Symlink and containment checks are unchanged in spirit: the inbound root must
be a real directory under the volume mount's parent and must not be a symlink.

## 9. Performance, memory and operational implications

One fewer nested bind; the drop mount is traversed directly.

## 10. Implementation, migration and recovery

Same change: API `resolve_inbound_root` and admin browse, Compose bind,
storage probe, tests and documentation. Migration is a Compose topology change
plus restart; no database change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
| --- | --- | --- | --- | --- |
| V01 | ADR-0047-C01 | Fixture layout tests | Volume and inbound are siblings | Passed (unit tests) |
| V02 | ADR-0047-C02 | `a_symlinked_inbound_root_cannot_relocate_outside_the_volume` | Refused | Passed (unit tests) |
| V03 | ADR-0047-C03 | Shared `resolve_inbound_root` | One resolution | Passed (code review) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
| --- | --- | --- |
| Refines | [ADR-0004](0004-automatic-ingest.md) | Moves the inbound root out of the volume root. |
| Related | [ADR-0002](0002-origin-and-storage.md) | Storage boundary and mounts. |
| Related | [ADR-0046](0046-reverse-proxy-front.md) | Same deployment. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
| --- | --- | --- | --- |
| 2026-12-06 | Proposed and Accepted | Project owner | Direct owner instruction recorded in front matter. |

## 14. As-built reconstruction and outstanding decisions

No outstanding decisions. The live CMA deployment adopts this topology at the
same owner instruction; qualification of real-library ingestion continues per
`design/SETUP-SERVER.md` phase 3 and 4.