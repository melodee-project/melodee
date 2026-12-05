---
id: ADR-0024
title: "API-only CLI"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - architecture
  - boundaries
summary: "The CLI uses only the API, never PostgreSQL, storage volumes or identity internals; canonical state and policy remain server-owned."
date_recorded: "2026-12-05"
date_proposed: null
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
refines:
  - ADR-0007
  - ADR-0008
  - ADR-0009
  - ADR-0011
related_adrs:
  - ADR-0007
  - ADR-0008
  - ADR-0009
  - ADR-0011
  - ADR-0025
legacy_ids:
  - cli/0001
  - design/adr/cli/0001-api-only.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0024. Historical status is preserved."
---

# ADR 0024 — API-only CLI

## 1. Context and problem statement

The Melodee CLI is an API consumer, not a second implementation of the server.
The legacy record fixes the boundary that matters: the CLI never directly
accesses PostgreSQL, storage volumes or identity internals. Canonical Track
identity and listener state remain server-owned, and Release membership and
occurrence identity are separate concepts that the CLI must not merge.

The problem the record addresses is the risk of inconsistent canonical state and
divergent authorization if a client were allowed to read or write the
persistence layer, resolve identity locally or re-implement server policy. An
independent database-based migration script was the concrete alternative that
was rejected. Local inspection is permitted only as safe preparation; it is not
a substitute for server-mediated state change. A consequence accepted by the
record is that live state changes depend on server contracts.

The legacy record carried the status "inherited architectural constraint" and
cited upstream ADRs 0001–0003 and 0005 in the former API sequence. Under the
migration metadata those legacy aliases correspond to canonical
[ADR-0007](0007-canonical-catalog.md),
[ADR-0008](0008-headless-services-and-storage-boundary.md),
[ADR-0009](0009-storage-and-ingestion.md) and
[ADR-0011](0011-query-and-user-state.md). This record is component-scoped to the
CLI and refines the canonical catalog, storage and query decisions for this
client.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The CLI must access product state only through the API. | Legacy CLI record 0001 (`cli/0001`), inherited architectural constraint | Prohibits direct PostgreSQL, storage-volume and identity-internal access |
| Canonical Track identity and user state remain server-owned. | Legacy CLI record 0001 (`cli/0001`) | The CLI must not resolve or mutate canonical identity locally |
| Release membership and occurrence identity are separate. | Legacy CLI record 0001 (`cli/0001`) | The CLI must not conflate membership with occurrence identity |
| Imports preserve order, repeats and evidence. | Legacy CLI record 0001 (`cli/0001`) | No duplicate-resolution logic may be pushed into the client |
| Avoid inconsistent canonical state and divergent authorization. | Legacy CLI record 0001 (`cli/0001`) | Primary driver for the API-only boundary |
| Live state changes depend on server contracts. | Legacy CLI record 0001 (`cli/0001`), recorded consequence | Requires the contract-first companion [ADR-0025](0025-contract-first.md) |
| Canonical catalog, storage and query decisions govern this client. | [ADR-0007](0007-canonical-catalog.md), [ADR-0009](0009-storage-and-ingestion.md), [ADR-0011](0011-query-and-user-state.md) | The CLI refines, and never overrides, the server-owned platform decisions |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| API-only CLI | One server-owned canonical state and one authorization path; the client cannot diverge from server policy (recorded rationale) | Live state changes depend on server contracts and availability (recorded consequence) | Selected by the legacy record |
| Independent database-based migration script | Not recorded in the legacy record | Rejected by the legacy record; direct database access would contradict the server-owned canonical-state boundary and risk inconsistent canonical state and divergent authorization | Rejected |
| Local inspection used for preparation | Safe preparation without changing live state | Cannot itself change server state | Permitted as safe preparation only; not a substitute for server-mediated changes |

## 4. Decision

The CLI uses only the API. It never directly accesses PostgreSQL, storage volumes
or identity internals. Canonical Track identity and user state remain
server-owned; Release membership and occurrence identity are separate. Imports
preserve order, repeats and evidence rather than implementing duplicate
resolution logic in the client. Local inspection is safe preparation only.

The decision fixes the client boundary and does not change the server-side
catalog, storage, identity or authorization rules. It does not authorize the CLI
to become a second canonical authority, and it explicitly excludes an
independent database-based migration script. Live state changes remain
contract-mediated, which is why this record depends on the contract-first
decision in [ADR-0025](0025-contract-first.md).

## 5. Rationale

The recorded rationale is explicit: the API-only boundary avoids inconsistent
canonical state and divergent authorization. A client that reads or writes
PostgreSQL, storage volumes or identity internals could establish a second
interpretation of canonical identity and policy, and an independent
database-based migration script was rejected for that reason.

Inferred from the recorded decision text: keeping canonical identity and policy
in one server-owned place also makes the CLI cheaper to keep correct, because
import ordering, repeats and evidence can be preserved without the client
needing duplicate-resolution rules that would have to track server behavior.
This inference is not attributed to the record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0024-C01 | The CLI MUST NOT access PostgreSQL, storage volumes or identity internals directly. | V01 |
| ADR-0024-C02 | Canonical Track identity and user state MUST remain server-owned; the CLI MUST NOT perform canonical resolution locally. | V02 |
| ADR-0024-C03 | Release membership and occurrence identity MUST remain separate in CLI data handling and reporting. | V03 |
| ADR-0024-C04 | Imports MUST preserve order, repeats and evidence and MUST NOT implement duplicate-resolution logic in the client. | V04 |
| ADR-0024-C05 | Local inspection MUST be read-only preparation and MUST NOT change live state. | V05 |
| ADR-0024-C06 | Live state changes MUST be performed through server contracts, never through a direct database or storage path. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- Canonical state and authorization remain single-sourced on the server.
- The CLI cannot silently diverge from server policy or catalog semantics.
- Import order, repeats and evidence are preserved without client-side
  duplicate-resolution behavior.

### Negative consequences and risks

- Live state changes depend on server contracts and server availability; the
  legacy record states this consequence explicitly.
- The CLI cannot repair, migrate or reconcile state directly through a database
  or storage path.
- The boundary is only as strong as the server contract it consumes; the
  companion contract-first decision is required.

### Compatibility and product behavior

This is an architectural boundary confirmation, not a runtime feature change.
Existing CLI behavior remains API-only. No API contract, stored data, migration
path or user-visible capability is changed by normalizing the record.

## 8. Security, privacy and data integrity

The API-only boundary limits the CLI's trust surface: it does not hold database
credentials, does not reach storage volumes and does not touch identity internals,
so it cannot bypass server-side authorization. Keeping canonical state
server-owned protects data integrity by preventing a client from writing a
second, potentially divergent interpretation of catalog or listener state. The
record does not define authentication or credential mechanisms for the CLI; those
are governed by [ADR-0025](0025-contract-first.md),
[ADR-0026](0026-security-and-portability.md) and
[ADR-0030](0030-device-auth-and-credential-store.md).

## 9. Performance, memory and operational implications

No performance, memory or operational measurement is recorded in the legacy
record. The API-only constraint means CLI operations are bounded by API latency
and availability, and the client has no direct database or storage access as a
fallback; the legacy record records the dependency on server contracts as an
accepted consequence. No throughput target, resource limit or observability
requirement is stated, so none is asserted here.

## 10. Implementation, migration and recovery

The implementation boundary is that the CLI remains an API consumer. Imports
preserve order, repeats and evidence; local inspection stays read-only; and the
rejected independent database-based migration script must not be implemented.
No data or configuration migration is part of this record. The record itself was
migrated from `design/adr/cli/0001-api-only.md` to the canonical flat directory
on 2026-12-05 with its substance preserved. Recovery of the pre-migration
document is a Git operation on the migration change; this record is the durable
canonical copy.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0024-C01 | Code and dependency review of the CLI for database drivers, storage mounts and identity-internal imports | No direct PostgreSQL, storage-volume or identity-internal code path exists | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0024-C02 | Review of CLI resolution paths for local canonical identity resolution | Canonical identity remains server-owned; client resolves nothing canonically | Planned — no execution evidence recorded |
| V03 | ADR-0024-C03 | Review of CLI membership and occurrence handling and its output types | Membership and occurrence identity stay separate | Planned — no execution evidence recorded |
| V04 | ADR-0024-C04 | Import-path tests and review for order, repeats and evidence retention | Imports preserve order, repeats and evidence; no duplicate-resolution logic | Planned — no execution evidence recorded |
| V05 | ADR-0024-C05 | Review that inspection commands perform no mutation calls | Inspection is read-only | Planned — no execution evidence recorded |
| V06 | ADR-0024-C06 | Review that every state-changing command uses a published API operation | Live state changes occur only through server contracts | Planned — no execution evidence recorded |

The legacy record contains no test output, benchmark or review report, so no
check is claimed as Passed. The recorded C3–C6 qualification activities belong to
[ADR-0025](0025-contract-first.md), [ADR-0028](0028-legacy-schema-verification.md),
[ADR-0029](0029-openapi-client.md) and [ADR-0031](0031-generated-operation-catalog.md)
and do not establish verification of these constraints.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0007](0007-canonical-catalog.md) | Applies the canonical catalog identity rules to the CLI boundary |
| Refines | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Applies the headless API and no-binary-database boundary to the CLI |
| Refines | [ADR-0009](0009-storage-and-ingestion.md) | Applies the storage and ingestion boundary to the CLI; no direct storage access |
| Refines | [ADR-0011](0011-query-and-user-state.md) | Applies the MQL and canonical user-state rules to the CLI |
| Related | [ADR-0025](0025-contract-first.md) | The contract authority that makes live state changes possible without direct access |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

The legacy status line cited upstream ADRs 0001–0003 and 0005 in the former API
sequence. Their canonical equivalents are ADR-0007, ADR-0008, ADR-0009 and
ADR-0011 respectively; the legacy identifiers remain in `legacy_ids` for
reference only and are not a parallel numbering system.

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: inherited architectural constraint | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0024 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the decision text is preserved and no observed implementation behavior is being
presented as owner intent.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0024). Resolving that gap requires a separate owner
  confirmation or durable approval artifact; this record does not supply one.
- No execution evidence for the constraints was recorded. Verification status is
  Planned, not Passed.
- The legacy alias mapping to the canonical upstream ADRs should remain tracked in
  the migration crosswalk until the old directory is removed.
