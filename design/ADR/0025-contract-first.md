---
id: ADR-0025
title: "Upstream contract authority"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - contracts
  - versioning
summary: "The CLI pins the published OpenAPI artifact, invents no routes or authentication, and tolerates additive same-major changes only."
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
  - ADR-0024
related_adrs:
  - ADR-0016
  - ADR-0024
  - ADR-0029
legacy_ids:
  - cli/0002
  - design/adr/cli/0002-contract-first.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0025. Historical status is preserved."
---

# ADR 0025 — Upstream contract authority

## 1. Context and problem statement

The CLI is an API consumer and must remain one. Its legacy record states the
constraint directly: do not invent native routes or authentication. The upstream
OpenAPI 1.0.1 remediation-candidate artifact is the pinned contract, and C3–C6
were implemented against the published contract and qualified with the disposable
harness.

The record also fixes a specific endpoint detail: `/healthz` remains the
unversioned liveness endpoint, while the authoritative `/api/v1` OpenAPI artifact
is vendored and drift-checked and the C3 client consumes only published
operations. Without this discipline, temporary examples or local drafts could be
mistaken for server requirements, producing churn and a client that demands
behavior the server never published.

The legacy record carried the status "inherited contract constraint". Under the
migration metadata, related canonical decisions are
[ADR-0016](0016-ecosystem-versioning.md) for ecosystem versioning and
[ADR-0029](0029-openapi-client.md) for the typed client implementation. This
record refines the API-only boundary in [ADR-0024](0024-api-only.md) by defining
how contract-mediated state change is executed.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Do not invent native routes or authentication. | Legacy CLI record 0002 (`cli/0002`), inherited contract constraint | The CLI may use only published server operations |
| `/healthz` remains the unversioned liveness endpoint. | Legacy CLI record 0002 (`cli/0002`) | Liveness probing must not be versioned or replaced by a client invention |
| The authoritative `/api/v1` OpenAPI artifact is vendored and drift-checked. | Legacy CLI record 0002 (`cli/0002`) | Contract fidelity is verified against the pinned artifact |
| The C3 client consumes only published operations. | Legacy CLI record 0002 (`cli/0002`) | No private or speculative endpoint may be called |
| Pin future published OpenAPI artifacts and hashes. | Legacy CLI record 0002 (`cli/0002`) | Keeps client qualification reproducible |
| Test generated or reviewed bindings against the real API and isolate test mocks. | Legacy CLI record 0002 (`cli/0002`) | Contract compatibility is proven against the server, not only simulated |
| Report unavailable capabilities explicitly. | Legacy CLI record 0002 (`cli/0002`) | Missing server behavior must not be papered over |
| Local drafts are labeled distinct from native interchange. | Legacy CLI record 0002 (`cli/0002`) | Prevents temporary examples from becoming server requirements |
| Tolerate additive same-major contract changes; a new major requires a client update. | Legacy CLI record 0002 (`cli/0002`), recorded consequence | Defines the compatibility window |
| Ecosystem versioning is separately governed. | [ADR-0016](0016-ecosystem-versioning.md) | The CLI's API major declaration must follow the ecosystem versioning decision |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Pin the published artifact and consume only published operations | Reduces churn and avoids turning temporary examples into server requirements (recorded rationale) | The client cannot use unpublished server behavior and must wait for a published contract | Selected by the legacy record |
| Invent native routes or authentication in the CLI | Not recorded in the legacy record | Contradicts server contract authority and would turn unsupported expectations into de facto requirements | Rejected |
| Treat a local draft or temporary example as native interchange | Not recorded in the legacy record | Diffuses authority, causes churn and makes temporary examples look like server requirements (recorded rationale) | Rejected; local drafts are labeled distinct from native interchange |
| Validate bindings only with isolated mocks | Not recorded in the legacy record | Does not prove compatibility with the real served artifact | Not sufficient; the record requires testing against the real API with isolated mocks |

## 4. Decision

The CLI consumes the published contract only. The upstream OpenAPI 1.0.1
remediation-candidate artifact is pinned; `/healthz` remains the unversioned
liveness endpoint; the authoritative `/api/v1` OpenAPI artifact is vendored and
drift-checked; and the C3 client consumes only published operations. The CLI does
not invent native routes or authentication.

Future published OpenAPI artifacts and their hashes are pinned. Generated or
reviewed bindings are tested against the real API, test mocks are isolated, and
unavailable capabilities are reported explicitly. Local drafts are labeled
distinct from native interchange. C3–C6 are implemented against the published
contract and were qualified with the disposable harness, as recorded.

Compatibility is deliberately bounded: additive same-major contract changes are
tolerated, while a new major requires a client update. For C4, the CLI uses the
published device grant and Linux OS credential storage; browser Auth UI approval,
non-Linux storage and independent security review remain external, as recorded
and as detailed in [ADR-0030](0030-device-auth-and-credential-store.md). This
record does not modify the server contract, the API release process or the
ecosystem versioning policy.

## 5. Rationale

The recorded rationale is explicit: pinning the published artifact and refusing
to invent routes reduces churn and avoids turning temporary examples into server
requirements. The record also ties verification to the real artifact by requiring
published artifacts and hashes to be pinned, bindings to be tested against the
real API, mocks to be isolated and unavailable capabilities to be reported
explicitly.

Inferred from the recorded decision text: drift-checking a vendored artifact
keeps the client and server disagreement detectable at build time instead of at
runtime, and separating local drafts from native interchange stops a working
example from silently acquiring contract authority. This inference is not
attributed to the record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0025-C01 | The CLI MUST NOT invent native routes or authentication operations that the published contract does not define. | V01 |
| ADR-0025-C02 | `/healthz` MUST remain the unversioned liveness endpoint. | V02 |
| ADR-0025-C03 | The authoritative `/api/v1` OpenAPI artifact MUST be vendored and drift-checked. | V03 |
| ADR-0025-C04 | The C3 client MUST consume only published operations. | V04 |
| ADR-0025-C05 | Future published OpenAPI artifacts and their hashes MUST be pinned. | V05 |
| ADR-0025-C06 | Generated or reviewed bindings MUST be tested against the real API; test mocks MUST be isolated; unavailable capabilities MUST be reported explicitly. | V06 |
| ADR-0025-C07 | Local drafts MUST be labeled distinct from native interchange. | V07 |
| ADR-0025-C08 | Additive same-major contract changes MUST be tolerated, and a new major version MUST require a client update. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- The client cannot silently depend on unpublished server behavior.
- Drift between the vendored artifact and the server is detectable.
- Temporary examples cannot become requirements by accident.
- The compatibility rule gives a predictable upgrade path: additive changes
  within the same major are tolerated, a new major needs a client update.

### Negative consequences and risks

- The client cannot use useful unpublished behavior and must wait for the server
  to publish it.
- A new major contract requires client work; that cost is accepted by the record.
- Qualification with the disposable harness is bounded evidence and is not a
  production claim; C4 browser approval, non-Linux storage and independent
  security review remain external.

### Compatibility and product behavior

The record defines the CLI's compatibility contract: same-major additive changes
are tolerated and a new major forces a client update. It does not change the
server's `/api/v1` contract or the unversioned `/healthz` liveness endpoint. The
recorded C3–C6 implementation and harness qualification are preserved as
historical status; normalizing the record changes no CLI behavior.

## 8. Security, privacy and data integrity

The contract boundary is a security boundary: the CLI does not invent
authentication, so authentication remains server-owned, and the client consumes
only published operations. The record's C4 note keeps the published device grant
and Linux OS credential storage in scope while leaving browser approval,
non-Linux storage and independent security review external. Testing against real
API responses rather than mocks reduces the risk of accepting a client shape the
server never produces. No credentials, secrets or personal data are introduced by
this record; credential handling is governed by
[ADR-0026](0026-security-and-portability.md) and
[ADR-0030](0030-device-auth-and-credential-store.md).

## 9. Performance, memory and operational implications

No performance, memory or operational measurement is recorded in the legacy
record. Contract pinning and drift checks are build-time concerns; the disposable
harness qualification is a test-environment activity, not a production
deployment. The record does not set latency, throughput or resource targets for
the CLI, and none is asserted here.

## 10. Implementation, migration and recovery

The implementation approach is to consume only published operations from the
vendored `/api/v1` artifact, keep `/healthz` unversioned, pin future artifacts
and hashes, test bindings against the real API with isolated mocks, and report
unavailable capabilities explicitly. C3–C6 were implemented against the
published contract and qualified with the disposable harness, per the legacy
record. The C4 portion uses the published device grant and Linux OS credential
storage, with browser approval, non-Linux storage and independent security
review remaining external. The record migrated from
`design/adr/cli/0002-contract-first.md` to the canonical flat directory on
2026-12-05; recovery of the pre-migration document is a Git operation on the
migration change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0025-C01 | Review of CLI command and HTTP surfaces against the published artifact | No unpublished route or authentication mechanism exists | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0025-C02 | Contract and client review that liveness uses unversioned `/healthz` | Liveness remains unversioned | Recorded — the legacy record states `/healthz` remains the unversioned liveness endpoint; no test output cited |
| V03 | ADR-0025-C03 | Drift check between the vendored artifact and the authoritative `/api/v1` OpenAPI artifact | No drift; the vendored copy matches the authoritative artifact | Recorded — the legacy record states the artifact is vendored and drift-checked; no command output cited |
| V04 | ADR-0025-C04 | Review of the C3 operation set against the published artifact | Only published operations are consumed | Recorded — the legacy record states the C3 client consumes only published operations; no test output cited |
| V05 | ADR-0025-C05 | Review of the pinning and hash procedure for future published artifacts | Future artifacts and hashes are pinned | Planned — procedure recorded, execution not evidenced |
| V06 | ADR-0025-C06 | Real-API binding tests with isolated mocks; explicit capability reporting | Bindings match the real API; unavailable capabilities are reported | Recorded — the legacy record states C3–C6 were qualified with the disposable harness; no report cited |
| V07 | ADR-0025-C07 | Review of draft labeling and interchange documentation | Local drafts are visibly distinct from native interchange | Planned — no execution evidence recorded |
| V08 | ADR-0025-C08 | Compatibility review of the artifact major declaration and client update policy | Same-major additive changes work; a new major requires a client update | Planned — no execution evidence recorded |

The legacy record contains no test output, harness report or review artifact, so
no constraint is claimed as Passed. "Recorded" entries reflect implementation or
qualification statements in the legacy text and are not independent evidence.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0024](0024-api-only.md) | Defines contract-mediated state change for the API-only CLI boundary |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | The CLI's contract major declaration must follow the ecosystem versioning decision |
| Related | [ADR-0029](0029-openapi-client.md) | The handwritten typed client implements this contract authority for the C3 surface |
| Reference | [ADR-0030](0030-device-auth-and-credential-store.md) | C4 device grant and credential storage; browser approval, non-Linux storage and independent security review remain external |
| Reference | `api/openapi/v1/openapi.json` | The only authoritative OpenAPI artifact consumed by this decision |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: inherited contract constraint | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0025 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the contract authority and qualification statements are preserved as recorded, not
inferred from implementation.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0025). Resolving that gap requires a separate owner
  confirmation or durable approval artifact.
- C4 browser Auth UI approval, non-Linux credential storage and independent
  security review remain external, as the legacy record states.
- The verification status is Recorded or Planned, never Passed; no harness report
  or drift-check output is cited by the legacy record.
