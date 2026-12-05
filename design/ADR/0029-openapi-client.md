---
id: ADR-0029
title: "Handwritten typed client over the pinned OpenAPI artifact"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - contracts
  - client
summary: "C3 uses a strongly typed handwritten client over the pinned OpenAPI artifact instead of an opaque generated crate or untyped JSON forwarding."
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
  - ADR-0025
related_adrs:
  - ADR-0025
  - ADR-0031
legacy_ids:
  - cli/0006
  - design/adr/cli/0006-openapi-client.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0029. Historical status is preserved."
---

# ADR 0029 — Handwritten typed client over the pinned OpenAPI artifact

## 1. Context and problem statement

The upstream native API publishes an authoritative OpenAPI 3.1 artifact
(contract `1.0.1`, URL major `1`). C3 needs a small surface: liveness, contract
and capability negotiation, search, Artist/Release/Track browsing and
inspection, and account favorite list/show/add/remove. The rest of the published
artifact — play events, automation-token management and passkey sign-in — is
outside this packet.

C3 therefore has a narrowly bounded job. The question the record answers is how
to implement that job against the pinned artifact without either generating an
opaque client the team cannot review or forwarding raw JSON that enforces no
typing or version negotiation. The record chooses a strongly typed, handwritten
Rust client over the pinned artifact and keeps contract drift and compatibility
checks explicit.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The upstream native API publishes an authoritative OpenAPI 3.1 artifact (contract `1.0.1`, URL major `1`). | Legacy CLI record 0006 (`cli/0006`) | The client surface is defined by that artifact |
| C3 needs liveness, contract and capability negotiation, search, Artist/Release/Track browsing and inspection, and account favorites list/show/add/remove. | Legacy CLI record 0006 (`cli/0006`) | Defines the implemented C3 surface |
| Play events, automation-token management and passkey sign-in are outside the C3 packet. | Legacy CLI record 0006 (`cli/0006`) | Excluded from this client slice |
| Vendor the exact artifact, pin its SHA-256 and validate it in the gate. | Legacy CLI record 0006 (`cli/0006`) | Contract drift control |
| Implement the C3 surface as strongly typed, handwritten Rust using the existing `serde`/`reqwest` stack. | Legacy CLI record 0006 (`cli/0006`) | Fixes the implementation approach |
| Every path, query parameter and required response field is taken from the artifact. | Legacy CLI record 0006 (`cli/0006`) | No invented client surface |
| Unknown response fields are ignored per the upstream compatibility policy. | Legacy CLI record 0006 (`cli/0006`) | Forward compatibility with additive server changes |
| The live suite compares served `/api/v1/openapi.json` bytes with the pinned artifact and checks the contract version/major. | Legacy CLI record 0006 (`cli/0006`) | Qualification-time proof that artifact and server agree |
| Reject a different URL major, an older contract version, unsupported operations and malformed responses with actionable contract errors. | Legacy CLI record 0006 (`cli/0006`) | Explicit compatibility failure behavior |
| Keep transport limits, no-redirect policy, TLS verification and bearer-only credential handling unchanged. | Legacy CLI record 0006 (`cli/0006`) | Security behavior is preserved |
| The Release membership track mismatch was corrected and retained in 1.0.0; the client models `TrackRef {id,title}`. | Legacy CLI record 0006 (`cli/0006`) | Prevents fabricating fields the server does not send |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Strongly typed, handwritten Rust client over the pinned artifact | Small reviewed surface for thirteen operations; reuses `serde`/`reqwest`; no generator dependency (recorded) | Adding a published operation requires extending the typed DTOs/client and the contract test (recorded) | Selected by the legacy record |
| Generated client | Not recorded as an advantage in the legacy record | No reviewed/pinned generator is part of the toolchain; a generated crate adds a large, opaque diff and a new build dependency for thirteen operations and would still need the same contract/drift checks | Rejected |
| Untyped JSON forwarding | Not recorded as an advantage in the legacy record | Does not enforce required fields, typing or version negotiation and leaks server shapes into ad-hoc output | Rejected |
| Inventing routes or fields for missing server behavior | Not recorded as an advantage in the legacy record | Not authorized; C3 uses only the published operations | Rejected |

## 4. Decision

The exact artifact is vendored, its SHA-256 is pinned and it is validated in the
gate. The C3 surface is implemented as strongly typed, handwritten Rust using the
existing `serde`/`reqwest` stack. Every path, query parameter and required
response field is taken from the artifact. Unknown response fields are ignored
per the upstream compatibility policy.

The link between artifact and server is verified at qualification time: the live
suite compares the served `/api/v1/openapi.json` bytes with the pinned artifact
and checks the contract version and major. The client rejects a different URL
major, an older contract version, unsupported operations and malformed responses
with actionable contract errors. Transport limits, the no-redirect policy, TLS
verification and bearer-only credential handling remain unchanged.

Adding another published operation means extending the typed DTOs/client and the
contract test. A broad admin surface or a larger generated client remains a
future decision, not a reason to weaken this slice.

## 5. Rationale

Recorded rationale appears in the rejected alternatives: there is no reviewed or
pinned generator in the toolchain; a generated crate would add a large, opaque
diff and a new build dependency for thirteen operations and would still need the
same contract and drift checks; and untyped JSON forwarding would fail to enforce
required fields, typing or version negotiation while leaking server shapes into
ad-hoc output.

Inferred from the recorded decision text: a small handwritten client keeps the
implemented surface reviewable and makes contract errors explicit at the boundary,
which is why the record treats missing server behavior as something to report
rather than to fake with invented routes. This inference is not attributed to the
record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0029-C01 | The exact artifact MUST be vendored, its SHA-256 pinned and its integrity validated in the gate. | V01 |
| ADR-0029-C02 | The C3 surface MUST be implemented as strongly typed, handwritten Rust using the existing `serde`/`reqwest` stack. | V02 |
| ADR-0029-C03 | Every path, query parameter and required response field MUST be taken from the artifact. | V03 |
| ADR-0029-C04 | Unknown response fields MUST be ignored per the upstream compatibility policy. | V04 |
| ADR-0029-C05 | The qualification live suite MUST compare served `/api/v1/openapi.json` bytes with the pinned artifact and check the contract version and major. | V05 |
| ADR-0029-C06 | The client MUST reject a different URL major, an older contract version, unsupported operations and malformed responses with actionable contract errors. | V06 |
| ADR-0029-C07 | Transport limits, the no-redirect policy, TLS verification and bearer-only credential handling MUST remain unchanged. | V07 |
| ADR-0029-C08 | The client MUST model the published `TrackRef {id,title}` and MUST NOT fabricate favorite or duration values. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- The C3 surface stays small, typed and reviewable.
- Contract drift and version mismatch are detected against the pinned artifact.
- Unknown additive response fields do not break the client.
- `serde`/`reqwest` reuse avoids a new generator dependency.

### Negative consequences and risks

- Every new published operation requires extending the typed DTOs/client and the
  contract test.
- The accepted slice deliberately does not cover play events, automation-token
  management or passkey sign-in.
- The live-suite byte comparison depends on a reachable server and pinned
  artifact at qualification time.
- A broad admin surface or a larger generated client is deferred to a future
  decision.

### Compatibility and product behavior

The client tolerates additive same-major contract changes by ignoring unknown
response fields, rejects a different URL major or an older contract version, and
reports actionable contract errors. The released `1.0.0` behavior is preserved:
the former Release membership track mismatch, where a membership track was
declared as a full `Track` but serialized as `{id,title}`, was corrected by an
earlier development revision and retained in `1.0.0`; the client models the
published `TrackRef {id,title}` and never fabricates favorite or duration values.
The ADR migration changes no runtime behavior.

## 8. Security, privacy and data integrity

Transport limits, the no-redirect policy, TLS verification and bearer-only
credential handling remain unchanged, so this client decision does not weaken
transport security. The client accepts only published operations and rejects
malformed or incompatible responses with explicit contract errors rather than
guessing. Data integrity is supported by never fabricating favorite or duration
values and by modeling the published `TrackRef {id,title}` shape. Credential
custody and storage are governed by
[ADR-0026](0026-security-and-portability.md) and
[ADR-0030](0030-device-auth-and-credential-store.md).

## 9. Performance, memory and operational implications

No performance or memory measurement is recorded in the legacy record. The client
is a small typed surface over one pinned artifact, and qualification includes a
live byte comparison against the served artifact. No latency, throughput or
resource target is stated, and none is asserted here. The operational cost is the
need to extend and test the typed client when published operations are added.

## 10. Implementation, migration and recovery

Implemented as a strongly typed handwritten Rust client with vendored pinned
artifact, SHA-256 validation in the gate, artifact-derived paths, query
parameters and required response fields, unknown-field tolerance, and explicit
contract errors for major/version mismatch, unsupported operations and malformed
responses. The qualification live suite compares served `/api/v1/openapi.json`
bytes with the pinned artifact and checks the contract version and major. The
record migrated from `design/adr/cli/0006-openapi-client.md` to the canonical
flat directory on 2026-12-05; pre-migration recovery is a Git operation on the
migration change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0029-C01 | Gate check of the vendored artifact and its pinned SHA-256 | Artifact hash matches the pin and the gate validates it | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0029-C02 | Review of the client implementation against the C3 surface | Strongly typed handwritten Rust on `serde`/`reqwest`, not a generated crate | Planned — no execution evidence recorded |
| V03 | ADR-0029-C03 | Compare client paths, query parameters and required fields with the artifact | Every path, parameter and required field is artifact-derived | Planned — no execution evidence recorded |
| V04 | ADR-0029-C04 | Response tests with additional unknown fields | Unknown fields are ignored without failure | Planned — no execution evidence recorded |
| V05 | ADR-0029-C05 | Qualification live suite comparing served `/api/v1/openapi.json` bytes with the pin and checking version/major | Bytes match and contract version/major are correct | Planned — the process is recorded; no live-suite report cited |
| V06 | ADR-0029-C06 | Negative tests for URL major, older contract version, unsupported operation and malformed response | Each case produces an actionable contract error | Planned — no execution evidence recorded |
| V07 | ADR-0029-C07 | Transport configuration review for redirects, TLS, bearer-only handling and limits | Transport behavior is unchanged | Planned — no execution evidence recorded |
| V08 | ADR-0029-C08 | Response-model review and tests for `TrackRef {id,title}` and absent favorite/duration values | Published shape is modeled; no values are fabricated | Recorded — the legacy record states the client models `TrackRef` and does not fabricate values; no test output cited |

The legacy record contains no test output or live-suite report, so "Recorded"
reflects the legacy text and no check is claimed as Passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0025](0025-contract-first.md) | Implements the contract authority for the C3 client surface |
| Related | [ADR-0025](0025-contract-first.md) | The pinned-artifact and compatibility rules this client follows |
| Related | [ADR-0031](0031-generated-operation-catalog.md) | The generated operation catalog that extends this approach to the administrative surface |
| Reference | [ADR-0016](0016-ecosystem-versioning.md) | Ecosystem versioning that governs the contract major |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: accepted for C3 | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0029 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the rejected alternatives and the `TrackRef` history are preserved as recorded.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0029). Resolving that gap requires a separate owner
  confirmation or durable approval artifact.
- A broad admin surface or a larger generated client remains a future decision,
  not a reason to weaken this slice.
- Play events, automation-token management and passkey sign-in remain outside the
  C3 packet.
- No test output or live-suite report is cited; verification is Planned or
  Recorded, never Passed.
