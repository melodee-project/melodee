---
id: ADR-0002
title: "Candidate same-origin edge and storage layout"
status: Accepted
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
summary: "Revised proposal for a minimum same-origin HTTPS edge, private database network and persistent volume boundary; external proxy/automatic TLS deferred; requires an owner decision."
date_recorded: "2026-12-01"
date_proposed: "2026-12-01"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner confirmation in session on 2026-12-05 of the revised minimum-boundary ADR-0002."
status_authority: "Project owner"
status_reference: "Owner confirmation in session on 2026-12-05 of the revised minimum-boundary ADR-0002."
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
qualification: "Accepted on 2026-12-05 after the owner confirmed the revised minimum deployable boundary. External proxy/automatic TLS, the Admin UI HTTP 8080 contract, multi-architecture/IPv6 and orchestration choices remain deferred to separate decisions. Implementation and the V05–V09 probes remain separate qualification work."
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

The accepted decision is:

- A same-origin HTTPS edge (repository nginx or a supported external proxy); the
  API listens on internal HTTP but has one same-origin public URL; static UI
  containers are separate; the database is on a private network with no non-edge
  host ports.
- Use the current upstream Auth UI template mount adapter; the Admin UI HTTP 8080
  contract is deferred to a separate decision (C10); preserve `Origin`/`Sec-Fetch`
  headers and cookies.
- Default to a loopback bind; the operator supplies DNS and certificates. The CLI
  reaches the same origin through an internal DNS alias.
- Keep media and database storage persistent with stable volume mount paths and no
  binary Catalog blobs.
- First-install migration is explicit; startup performs a non-mutating schema
  check. Do not perform an in-place automatic legacy upgrade, ship default
  credentials or expose the service publicly.


### Revision 2026-12-05 — narrowed minimum boundary

The owner-directed review recommends accepting the minimum deployable boundary
first and deferring broader deployment choices. This revision therefore narrows
the proposal to:

- a same-origin HTTPS edge that terminates TLS and presents one public origin; the
  edge may be the repository nginx configuration or a supported external proxy,
  and the exact choice remains an owner decision before acceptance;
- the API on internal HTTP behind that edge, with separate static UI containers;
- PostgreSQL on a private network with no non-edge host ports;
- persistent media and database storage at stable volume mount paths, with no
  binary objects in the database;
- no default credentials and an explicit first-install migration with a documented
  rollback; no automatic in-place legacy upgrade.

Explicitly deferred to separate decisions: automatic TLS/secret-manager
integration, external-proxy support commitments, the proposed Admin UI HTTP 8080
contract, multi-architecture and IPv6 commitments, and service-mesh/orchestration
choices. Deferral does not weaken C01–C05; it keeps the first acceptance decision
small and testable.

## 5. Rationale

The proposed layout satisfies the same-origin browser requirement, keeps the
database off the public network and preserves a clear storage boundary. The
trade-off is additional deployment components and operator-supplied TLS material.
The owner has not accepted these trade-offs; the proposal remains open.

## 6. Binding architectural constraints and invariants

These constraints are binding for the accepted minimum boundary; implementation
and qualification conditions remain mandatory:

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0002-C01 | Public traffic MUST enter through the HTTPS edge; the API MUST expose one same-origin public URL. | V01 |
| ADR-0002-C02 | The database MUST NOT be reachable from non-edge host ports. | V02 |
| ADR-0002-C03 | Media and database storage MUST persist at stable volume mount paths. | V03 |
| ADR-0002-C04 | The service MUST NOT ship default credentials or perform an automatic in-place legacy upgrade. | V04 |
| ADR-0002-C05 | `Origin` and `Sec-Fetch-*` headers MUST be preserved end to end. | V01 |
| ADR-0002-C06 | The exact TLS edge (repository nginx or a supported external proxy) MUST be recorded and tested before acceptance; automatic TLS is not implied. | V05 |
| ADR-0002-C07 | The edge MUST preserve long-lived streaming, SSE, byte-range and upgrade semantics required by the API and UIs. | V06 |
| ADR-0002-C08 | First-install migration MUST have a documented rollback, and backup/restore MUST be exercised before acceptance. | V07 |
| ADR-0002-C09 | Host-port, IPv6 and multi-architecture behavior MUST be documented and verified for the accepted minimum boundary. | V08 |
| ADR-0002-C10 | The Admin UI HTTP 8080 contract MUST NOT be implemented under this decision; it requires a separate Accepted decision. | V09 |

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

Implementation is authorized by the accepted minimum-boundary decision. Existing
deployment guidance in
`design/ARCHITECTURE.md`, `design/COMPONENT-CONTRACTS.md` and `design/STATUS.md`
remains operative. Before acceptance, implement or record the executable probes in
section 11 for edge routing/header preservation, database isolation, persistent
volumes, first-install migration rollback, backup/restore and the documented edge
choice. The exact TLS edge, external-proxy commitment and Admin UI 8080 contract
remain deferred.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0002-C01, C05 | Edge-routing tests with a disposable nginx/OpenSSL stack | Same-origin routing and header preservation | Planned; existing edge tests cover adjacent behavior |
| V02 | ADR-0002-C02 | Compose/network review and probe from outside the edge | Database not reachable on host ports | Planned |
| V03 | ADR-0002-C03 | Volume mount and restart test | Data persists at stable paths | Planned |
| V04 | ADR-0002-C04 | First-install and schema-check test | Explicit migration; no default credentials; no automatic legacy upgrade | Planned |
| V05 | ADR-0002-C06 | Record and exercise the chosen TLS edge (repository nginx or supported external proxy) | The accepted edge is documented and reproducible | Planned |
| V06 | ADR-0002-C07 | Streaming/SSE/range/upgrade probe through the edge | Long-lived and ranged responses work through the accepted edge | Planned |
| V07 | ADR-0002-C08 | First-install migration rollback and backup/restore rehearsal | Migration can be rolled back; backup restores | Planned |
| V08 | ADR-0002-C09 | Host-port, IPv6 and multi-arch checks | Documented minimum behavior is verified | Planned |
| V09 | ADR-0002-C10 | Scope review of the implementation plan | No Admin UI 8080 contract is implemented under this decision | Review |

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
| 2026-12-05 | Revised (Proposed at the time) | Owner-directed review | Narrowed to the minimum deployable boundary; external proxy/automatic TLS and Admin UI 8080 contract deferred |
| 2026-12-05 | Accepted | Project owner | Owner confirmed the revised minimum-boundary decision; deferred items remain separate decisions |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The owner accepted the revised
minimum-boundary decision on 2026-12-05. The exact TLS edge remains a recorded
implementation choice under C06; external-proxy support commitments, automatic TLS,
the Admin UI 8080 contract, multi-architecture/IPv6 and orchestration remain
explicitly deferred to separate decisions. The V05–V09 probes and the recorded
migration/backup/restore work remain qualification requirements.
