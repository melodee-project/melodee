---
id: ADR-0002
title: "Candidate same-origin edge and storage layout"
status: Proposed
record_kind: decision
scope: platform
components:
  - distribution
  - infrastructure
  - api
  - admin-ui
  - auth-ui
  - cli
categories:
  - deployment
  - security
  - storage
summary: "Proposed dedicated nginx HTTPS edge, same-origin public surface, private database network and persistent storage layout; requires an explicit owner decision."
date_recorded: "2026-12-01"
date_proposed: "2026-12-01"
date_accepted: null
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0003
  - ADR-0006
legacy_ids:
  - "design/adr/0002-origin-and-storage.md"
qualification: "Open proposal, not accepted. It requires an explicit owner Accept or Supersede decision before it becomes architecture guidance. The operational deployment guidance currently lives in design/ARCHITECTURE.md, design/COMPONENT-CONTRACTS.md and design/STATUS.md. The 2026-12-01 proposal date is the earliest repository record date; the original proposal date was not separately recorded."
---

# ADR 0002 — Candidate same-origin edge and storage layout

## 1. Context and problem statement

The deployment model needed an explicit boundary for TLS termination, the public
same-origin surface, static UI delivery, database isolation and persistent media
storage. This record proposes one candidate layout. It is not qualified or
explicitly chosen by the owner, so implementing against it as accepted direction
would misrepresent current authority.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Same-origin HTTPS for browser and API traffic | [AGENTS.md](../../AGENTS.md) boundaries | A dedicated HTTPS edge fronts the public surface |
| The database must not be exposed | [AGENTS.md](../../AGENTS.md) storage boundaries | The database lives on a private network with no non-edge host ports |
| Media and database data must persist | [AGENTS.md](../../AGENTS.md) storage boundaries | Stable volume mount paths; no binary Catalog blobs |
| No in-place automatic legacy upgrade or default credentials | Pre-migration ADR 0002 | First-install migration is explicit; startup uses a non-mutating schema check |
| The CLI must reach the same origin | Pre-migration ADR 0002 | An internal DNS alias provides the same-origin path |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Dedicated nginx HTTPS edge with separate static UI containers | Clear trust boundary; same origin; private database network | More deployment components; operator must supply DNS and certificates | Proposed |
| A supported external proxy with automatic TLS | Less first-party edge work | New supported surface and secret contract needed | Consider after the baseline is proven |
| Expose API and database directly | Simple lab setup | Violates the same-origin and private-network boundaries | Rejected |
| Automatic in-place legacy upgrade | Fewer operator steps | Risks silent destructive migration of historical data | Rejected for the baseline |

## 4. Decision

This is a proposal and is not authorized architecture. It proposes:

- A dedicated nginx HTTPS edge; the API listens on internal HTTP but has one
  same-origin public URL; static UI containers are separate; the database is on a
  private network with no non-edge host ports.
- Use the current upstream Auth UI template mount adapter and a proposed HTTP 8080
  Admin UI contract; preserve `Origin`/`Sec-Fetch` headers and cookies.
- Default to a loopback bind; the operator supplies DNS and certificates. The CLI
  reaches the same origin through an internal DNS alias.
- Keep media and database storage persistent with stable volume mount paths and no
  binary Catalog blobs.
- First-install migration is explicit; startup performs a non-mutating schema
  check. Do not perform an in-place automatic legacy upgrade, ship default
  credentials or expose the service publicly.

## 5. Rationale

The proposed layout satisfies the same-origin browser requirement, keeps the
database off the public network and preserves a clear storage boundary. The
trade-off is additional deployment components and operator-supplied TLS material.
The owner has not accepted these trade-offs; the proposal remains open.

## 6. Binding architectural constraints and invariants

These constraints are proposed, not binding. If accepted they would become MUST
requirements:

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0002-C01 | Public traffic MUST enter through the HTTPS edge; the API MUST expose one same-origin public URL. | V01 |
| ADR-0002-C02 | The database MUST NOT be reachable from non-edge host ports. | V02 |
| ADR-0002-C03 | Media and database storage MUST persist at stable volume mount paths. | V03 |
| ADR-0002-C04 | The service MUST NOT ship default credentials or perform an automatic in-place legacy upgrade. | V04 |
| ADR-0002-C05 | `Origin` and `Sec-Fetch-*` headers MUST be preserved end to end. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- A clear same-origin trust boundary for cookies and CSRF.
- A private database network and explicit persistent storage.

### Negative consequences and risks

- More deployment components and operator-managed DNS, certificates and secrets.
- An external proxy/TLS integration would add a new supported surface if adopted.

### Compatibility and product behavior

The proposal has no accepted product-behavior change. It would constrain
deployment, not runtime contracts. The Admin UI HTTP 8080 contract remains a
proposal.

## 8. Security, privacy and data integrity

The proposal would strengthen the trust boundary: TLS at the edge, no direct
database exposure, preserved browser security headers and no default credentials.
It also requires a non-mutating startup schema check and an explicit first-install
migration to protect data integrity.

## 9. Performance, memory and operational implications

The edge and separate static containers add a small operational surface. Volume
layout and the non-mutating schema check affect startup and recovery behavior.
No performance target is established by this proposal.

## 10. Implementation, migration and recovery

Implementation is blocked on owner acceptance. Existing deployment guidance in
`design/ARCHITECTURE.md`, `design/COMPONENT-CONTRACTS.md` and `design/STATUS.md`
remains operative. Open questions and test requirements are recorded in
`COMPONENT-CONTRACTS` and `STATUS`. Recovery behavior must be defined before
acceptance.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0002-C01, C05 | Edge-routing tests with a disposable nginx/OpenSSL stack | Same-origin routing and header preservation | Planned; existing edge tests cover adjacent behavior |
| V02 | ADR-0002-C02 | Compose/network review and probe from outside the edge | Database not reachable on host ports | Planned |
| V03 | ADR-0002-C03 | Volume mount and restart test | Data persists at stable paths | Planned |
| V04 | ADR-0002-C04 | First-install and schema-check test | Explicit migration; no default credentials; no automatic legacy upgrade | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0003](0003-single-repository-consolidation.md) | The consolidation provides the deployment sources |
| Related | [ADR-0006](0006-flat-adr-directory-governance.md) | Governance decision for this ADR repository |
| Requirement | `design/COMPONENT-CONTRACTS.md` | Current component contracts and open deployment questions |
| Evidence | `design/STATUS.md` | Current operational status |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-01 | Proposed | Not recorded | Earliest repository record of the proposal; owner acceptance is outstanding |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding approval question: should the
owner accept the same-origin edge/storage layout, reject it, or supersede it with a
different deployment decision? No implementation may present this proposal as
accepted architecture while that question is unresolved.
