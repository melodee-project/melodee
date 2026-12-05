---
id: ADR-0027
title: "Native Rust, minimal runtime surface"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - rust
  - dependencies
summary: "A single native Rust crate with synchronous bounded HTTP, Clap, maintained serializers and no async runtime or workspace split without measured need."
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
refines: []
related_adrs:
  - ADR-0024
  - ADR-0025
legacy_ids:
  - cli/0004
  - design/adr/cli/0004-native-cli.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0027. Historical status is preserved."
---

# ADR 0027 — Native Rust, minimal runtime surface

## 1. Context and problem statement

The CLI is a small API client that performs one short request or local operation
per command. The legacy record fixes a deliberately minimal native toolchain so
the client stays buildable, auditable and fast to test: Rust edition 2024, the
same 1.100.1 toolchain as upstream, one crate with module boundaries, Clap,
synchronous Reqwest/Rustls and maintained serializers. Initial commands do one
short request or local operation, so no direct async runtime or terminal UI
framework is required.

The record also guards against premature complexity: async, typed table rendering
and a workspace split are to be reconsidered only on measured need. A reviewed
`Cargo.lock` is required and the full prechecks are run; unit and controlled HTTP
tests require no real service or PostgreSQL. MIT licensing follows upstream, with
the owner confirming publication.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Use Rust edition 2024 and the same 1.100.1 toolchain as upstream. | Legacy CLI record 0004 (`cli/0004`) | Pins the compiler and edition |
| Use one crate with module boundaries. | Legacy CLI record 0004 (`cli/0004`) | Avoids a workspace split without measured need |
| Use Clap, synchronous Reqwest/Rustls and maintained serializers. | Legacy CLI record 0004 (`cli/0004`) | Fixes the argument parsing, HTTP and serialization stack |
| Initial commands perform one short request or local operation. | Legacy CLI record 0004 (`cli/0004`) | Makes an async runtime and terminal UI framework unnecessary |
| Prefer simple key/value reporting and shell-friendly output. | Legacy CLI record 0004 (`cli/0004`) | Keeps output composable and simple |
| Reconsider async, typed table rendering or a workspace only on measured need. | Legacy CLI record 0004 (`cli/0004`) | Prevents speculative complexity |
| Retain the lockfile and run the full prechecks. | Legacy CLI record 0004 (`cli/0004`) | Reproducible builds and a reviewed dependency set |
| Unit and controlled HTTP tests must not require a real service or PostgreSQL. | Legacy CLI record 0004 (`cli/0004`) | Keeps everyday tests fast and hermetic |
| MIT licensing direction follows upstream; the owner confirms publication. | Legacy CLI record 0004 (`cli/0004`) | Licensing is aligned but publication approval is external |
| Dependency advisories must be remediated. | Legacy CLI record 0004 (`cli/0004`) | Advisories in `zip 2.6.1` forced an upgrade to `9.9.0` |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Single native Rust crate with synchronous bounded HTTP | Minimal runtime surface; no async runtime or workspace split is justified by measured need yet (recorded) | Commands must remain short and bounded | Selected by the legacy record |
| Async runtime | Not recorded in the legacy record | No measured need; initial commands are one short request or local operation | Not adopted; reconsider only on measured need |
| Workspace split | Not recorded in the legacy record | No measured need; adds build and maintenance overhead | Not adopted; reconsider only on measured need |
| Terminal UI framework | Not recorded in the legacy record | Not required by the recorded command scope | Not adopted |
| Typed table rendering | Not recorded in the legacy record | More complex than the recorded simple key/value and shell-friendly output | Not adopted; reconsider only on measured need |

## 4. Decision

The CLI uses Rust edition 2024 and the same 1.100.1 toolchain as upstream. It is
one crate with module boundaries, using Clap, synchronous Reqwest/Rustls and
maintained serializers. Initial commands perform one short request or local
operation; no direct async runtime or terminal UI framework is required. Output
prefers simple key/value reporting and stays shell-friendly. Async, typed table
rendering and a workspace split are reconsidered only on measured need.

The reviewed `Cargo.lock` is required and the full prechecks are run. Unit and
controlled HTTP tests require no real service or PostgreSQL. MIT licensing
follows upstream, with the owner confirming publication. The recorded dependency
consequence stands: advisories found in `zip 2.6.1` forced an upgrade to `9.9.0`.
This record does not add an async runtime, a workspace split or a UI framework,
and it does not authorize publication.

## 5. Rationale

Recorded rationale: no async runtime or workspace split is justified by measured
need yet, and simple key/value reporting plus shell-friendly output is preferred
for a client whose commands perform one short request or local operation. The
record also requires the full prechecks and a reviewed lockfile, and aligns MIT
licensing with upstream.

Inferred from the recorded decision text: synchronous bounded HTTP is sufficient
for a command that performs one short request, and keeping the crate single and
dependency-light reduces the audit surface and keeps unit and controlled HTTP
tests independent of a real service or PostgreSQL. This inference is not
attributed to the record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0027-C01 | The CLI MUST use Rust edition 2024 and toolchain 1.100.1, consistent with upstream. | V01 |
| ADR-0027-C02 | The CLI MUST remain one crate with module boundaries; a workspace split MUST NOT be introduced without measured need. | V02 |
| ADR-0027-C03 | The CLI MUST use Clap, synchronous Reqwest/Rustls and maintained serializers. | V03 |
| ADR-0027-C04 | Initial commands MUST perform one short request or local operation and MUST NOT require a direct async runtime or terminal UI framework. | V04 |
| ADR-0027-C05 | Output MUST prefer simple key/value reporting and shell-friendly formatting. | V05 |
| ADR-0027-C06 | The reviewed `Cargo.lock` MUST be retained and the full prechecks MUST be run. | V06 |
| ADR-0027-C07 | Unit and controlled HTTP tests MUST NOT require a real service or PostgreSQL. | V07 |
| ADR-0027-C08 | Async, typed table rendering or a workspace split MUST be reconsidered only on measured need. | V08 |
| ADR-0027-C09 | The licensing direction MUST follow upstream MIT, with publication confirmed by the owner. | V09 |
| ADR-0027-C10 | The reviewed lockfile MUST NOT retain the known `zip 2.6.1` advisories; the recorded upgrade is to `9.9.0`. | V10 |

## 7. Consequences and trade-offs

### Positive consequences

- A small, native, synchronous client with a minimal runtime surface.
- Fast unit and controlled HTTP tests that need no real service or PostgreSQL.
- Reproducible builds through a reviewed lockfile and full prechecks.
- A measured-need trigger prevents speculative async, UI or workspace
  complexity.

### Negative consequences and risks

- Synchronous bounded HTTP limits the client to short operations; concurrency or
  streaming needs would force a future measured-need decision.
- Keeping a single crate may eventually strain module boundaries as command
  surface grows.
- Publication remains an owner decision; this record does not authorize it.
- Dependency advisories are a continuing operational risk; the recorded
  `zip 2.6.1` advisory forced the `9.9.0` upgrade.

### Compatibility and product behavior

The record fixes the CLI runtime and dependency shape and does not change the
API contract or the API-only boundary. The migration itself changes no CLI
behavior. Publication and release remain outside this decision.

## 8. Security, privacy and data integrity

The minimal dependency surface reduces supply-chain exposure and keeps the
reviewed lockfile meaningful. Dependency advisories must be remediated; the
recorded `zip 2.6.1` advisories forced an upgrade to `9.9.0`. The record does not
define credential handling or data access itself; those remain governed by
[ADR-0024](0024-api-only.md), [ADR-0025](0025-contract-first.md) and
[ADR-0026](0026-security-and-portability.md). No secrets, personal data or new
trust boundary are introduced by the toolchain choice.

## 9. Performance, memory and operational implications

No performance or memory measurement is recorded. The record's working premise
is that a command performs one short request or local operation, so synchronous
HTTP and the absence of an async runtime are sufficient; this is not a measured
throughput claim. Build and test operations are expected to stay lightweight
because unit and controlled HTTP tests require no real service or PostgreSQL.
Operational publication remains an owner decision.

## 10. Implementation, migration and recovery

Implementation is the native Rust crate using edition 2024 and toolchain 1.100.1,
one crate with module boundaries, Clap, synchronous Reqwest/Rustls and maintained
serializers, with a reviewed `Cargo.lock` and full prechecks. The record migrated
from `design/adr/cli/0004-native-cli.md` to the canonical flat directory on
2026-12-05. Recovery of the pre-migration document is a Git operation on the
migration change. No application data or configuration migration is involved.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0027-C01 | Compile with the pinned toolchain and inspect edition settings | Edition 2024 and toolchain 1.100.1 compile cleanly | Recorded — the legacy record states compilation was exercised on the owner host; no output cited |
| V02 | ADR-0027-C02 | Review of crate and module layout | One crate with module boundaries; no workspace split | Planned — no execution evidence recorded |
| V03 | ADR-0027-C03 | Dependency and licence review of the lockfile | Clap, synchronous Reqwest/Rustls and maintained serializers are used | Recorded — the legacy record states dependency/licence policy was exercised; no output cited |
| V04 | ADR-0027-C04 | Review of command handlers for async runtime or terminal UI dependencies | No direct async runtime or terminal UI framework is required | Planned — no execution evidence recorded |
| V05 | ADR-0027-C05 | Output review and snapshot checks | Simple key/value and shell-friendly output | Planned — no execution evidence recorded |
| V06 | ADR-0027-C06 | Lockfile review and complete precheck run | Reviewed `Cargo.lock` retained; complete gate passes | Recorded — the legacy record states the lockfile and complete gate were exercised on the owner host; no output cited |
| V07 | ADR-0027-C07 | Test run with no service or PostgreSQL available | Unit and controlled HTTP tests pass without external services | Planned — no execution evidence recorded |
| V08 | ADR-0027-C08 | Review of measured-need evidence before async, tables or workspace | No speculative complexity is introduced | Planned — no execution evidence recorded |
| V09 | ADR-0027-C09 | Licence review and owner publication confirmation | MIT direction matches upstream; publication approved by the owner | Planned — publication confirmation is outstanding |
| V10 | ADR-0027-C10 | Dependency advisory review of the lockfile | The `zip 2.6.1` advisories are removed by the `9.9.0` upgrade | Recorded — the legacy record states the advisory forced the upgrade; no advisory report cited |

The legacy record contains no compiler, gate or advisory output, so "Recorded"
entries reflect statements in the legacy text and are not independently
reproduced evidence. No constraint is claimed as Passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0024](0024-api-only.md) | The API-only boundary this native client implements |
| Related | [ADR-0025](0025-contract-first.md) | The contract authority the client's synchronous HTTP stack consumes |
| Reference | [ADR-0026](0026-security-and-portability.md) | Credential, TLS and untrusted-file constraints that apply to this client |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: accepted; compilation, lockfile, dependency/licence policy and the complete gate exercised on the owner host | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0027 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the exercised gate, compilation and dependency/licence statements are reported as
recorded and are not presented as newly reproduced evidence.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0027). Resolving that gap requires a separate owner
  confirmation or durable approval artifact.
- Publication is not authorized by this record; the owner confirms publication.
- No measured-need evidence exists for async, typed table rendering or a
  workspace split, so those remain unadopted.
- No compiler, gate or advisory output is cited; verification is Recorded or
  Planned, never Passed.
