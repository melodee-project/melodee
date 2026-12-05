---
id: ADR-0026
title: "Secure, recoverable portability"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - security
  - portability
  - credentials
summary: "The CLI stores no credentials in profiles, uses validated TLS and OS credential protection, inspects untrusted files read-only and applies only server-owned durable plans."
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
  - ADR-0024
  - ADR-0028
  - ADR-0030
legacy_ids:
  - cli/0003
  - design/adr/cli/0003-security-and-portability.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0026. Historical status is preserved."
---

# ADR 0026 — Secure, recoverable portability

## 1. Context and problem statement

The CLI handles import, inspection and portability workflows around untrusted
legacy data and credentials. The legacy record fixes a set of behavioral
constraints for that work: store no credentials in profiles; require validated
TLS for remote authenticated operations, OS credential protection and server
authorization; inspect untrusted files read-only under bounds and never extract
legacy ZIPs; do not output personal row contents or adopt credential/role data;
verify schema and integrity before apply; preserve ambiguous items and intended
repetitions through durable server plan/revision/operation receipts; and make no
silent destructive replace.

The record carried the status "inherited behavioral constraints; local limits
exercised" and cited upstream ADRs 0004–0006 in the former API sequence. The
migration metadata maps those legacy aliases to canonical
[ADR-0010](0010-native-authentication.md),
[ADR-0011](0011-query-and-user-state.md) and
[ADR-0012](0012-operations-and-delivery.md). This record refines the API-only
boundary in [ADR-0024](0024-api-only.md): the CLI may inspect locally and prepare
work, but durable change stays server-authoritative.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Store no credentials in profiles. | Legacy CLI record 0003 (`cli/0003`), inherited behavioral constraints | Profile data cannot carry secrets |
| Require validated TLS for remote authenticated operations. | Legacy CLI record 0003 (`cli/0003`) | Plaintext or unvalidated remote authentication is prohibited |
| Use OS credential protection and server authorization. | Legacy CLI record 0003 (`cli/0003`) | Credential custody and authorization remain server/OS responsibilities |
| Inspect untrusted files read-only under bounds. | Legacy CLI record 0003 (`cli/0003`) | Local inspection must not mutate input |
| Never extract legacy ZIPs. | Legacy CLI record 0003 (`cli/0003`) | Inspection works on the archive without extraction |
| Do not output personal row contents or adopt credential/role data. | Legacy CLI record 0003 (`cli/0003`) | Privacy and credential separation constrain output and data models |
| Verify schema and integrity before apply. | Legacy CLI record 0003 (`cli/0003`) | Corrupt or contradictory inputs are rejected before durable change |
| Use durable server plan/revision/operation receipts to preserve ambiguous items and intended repetitions. | Legacy CLI record 0003 (`cli/0003`) | Recovery must be possible without silent loss |
| No silent destructive replace. | Legacy CLI record 0003 (`cli/0003`) | Conflict resolution must be explicit and reviewable |
| Local schema-1 integrity verification is read-only. | Legacy CLI record 0003 (`cli/0003`) | C2B work is implemented as inspection, not migration |
| C3 automation tokens are read from the environment or a private file, sent only over loopback/HTTPS and never persisted. | Legacy CLI record 0003 (`cli/0003`) | Unattended credentials must not be stored |
| C4 device login stores a scoped credential with Linux user-scoped `systemd-creds` and revokes it through the published endpoint. | Legacy CLI record 0003 (`cli/0003`) | Device credentials get dedicated OS-backed storage and revocation |
| Browser approval, non-Linux storage, account mapping and apply remain external/C5. | Legacy CLI record 0003 (`cli/0003`) | Those capabilities are not authorized by this record |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Store credentials in profiles | Not recorded in the legacy record | Violates the no-credentials-in-profiles constraint | Rejected |
| Use unvalidated TLS for remote authenticated operations | Not recorded in the legacy record | Violates the validated-TLS requirement and exposes credentials | Rejected |
| Extract legacy ZIPs before inspection | Not recorded in the legacy record | Violates the never-extract constraint and expands the untrusted-file attack surface | Rejected |
| Output personal row contents or adopt credential/role data | Not recorded in the legacy record | Violates privacy and credential separation constraints | Rejected |
| Apply without verifying schema and integrity | Not recorded in the legacy record | Risks corrupt or contradictory durable state | Rejected |
| Silent destructive replace | Not recorded in the legacy record | Loses ambiguous items and intended repetitions; explicitly prohibited | Rejected |
| Persist automation tokens | Not recorded in the legacy record | Violates the no-persisted-secret constraint | Rejected |
| Read-only bounded inspection plus server plan/revision/operation receipts | Preserves ambiguous items and intended repetitions and keeps durable change recoverable and server-authoritative (recorded) | Requires server round trips; C5 apply remains external | Selected by the legacy record |

## 4. Decision

The CLI stores no credentials in profiles. It requires validated TLS for remote
authenticated operations, uses OS credential protection and relies on server
authorization. It inspects untrusted files read-only under bounds and never
extracts legacy ZIPs. It does not output personal row contents and does not adopt
credential or role data. Schema and integrity are verified before apply, durable
server plan/revision/operation receipts preserve ambiguous items and intended
repetitions, and there is no silent destructive replace.

Local schema-1 integrity verification — unsigned manifest, checksums and counts,
observed schemas and evidence links — is implemented read-only. C3 automation
tokens are read from the environment or a private file, sent only over loopback
or HTTPS and never persisted. C4 device login stores a scoped credential with
Linux user-scoped `systemd-creds` and revokes it through the published endpoint.
Browser approval, non-Linux storage, account mapping and apply remain
external/C5 and are not authorized here.

## 5. Rationale

Recorded rationale in the legacy text: verification must precede apply, durable
server receipts must preserve ambiguous items and intended repetitions, and no
silent destructive replace is permitted. The record also inherits upstream
authentication, user-state and operations constraints rather than restating them.

Inferred from the recorded decision text: keeping secrets out of profiles and
automation-token persistence, refusing to extract untrusted archives, and
depending on server-owned receipts together prevent the two failure modes the
constraints imply — credential disclosure and unrecoverable, silent data loss.
This inference is not attributed to the record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0026-C01 | Profiles MUST NOT contain credentials. | V01 |
| ADR-0026-C02 | Remote authenticated operations MUST use validated TLS. | V02 |
| ADR-0026-C03 | Credential protection MUST use the OS credential store, and authorization MUST remain server-side. | V03 |
| ADR-0026-C04 | Untrusted files MUST be inspected read-only under bounds, and legacy ZIPs MUST NOT be extracted. | V04 |
| ADR-0026-C05 | The CLI MUST NOT output personal row contents and MUST NOT adopt credential or role data. | V05 |
| ADR-0026-C06 | Schema and integrity MUST be verified before apply. | V06 |
| ADR-0026-C07 | Durable server plan/revision/operation receipts MUST preserve ambiguous items and intended repetitions. | V07 |
| ADR-0026-C08 | The CLI MUST NOT perform a silent destructive replace. | V08 |
| ADR-0026-C09 | Local schema-1 integrity verification MUST remain read-only. | V09 |
| ADR-0026-C10 | Automation tokens MUST be read from the environment or a private file, sent only over loopback or HTTPS, and MUST NOT be persisted. | V10 |
| ADR-0026-C11 | C4 device credentials MUST be stored with Linux user-scoped `systemd-creds` and revoked through the published endpoint. | V11 |

## 7. Consequences and trade-offs

### Positive consequences

- Credentials are not leaked through profile files or persisted automation
  tokens.
- Read-only bounded inspection and no-extraction handling limit exposure to
  untrusted legacy packages.
- Verified schema and integrity plus durable server receipts make recovery
  possible and prevent silent destructive loss.
- The C4 credential lifecycle is scoped and revocable through a published
  endpoint.

### Negative consequences and risks

- Apply remains externally constrained and server-authoritative; the CLI cannot
  complete C5 work from this record alone.
- Browser approval, non-Linux credential storage and account mapping are
  external, so the secure portability story is incomplete outside the recorded
  scope.
- Refusing silent replacement can require explicit conflict handling rather than
  a simple overwrite.
- The record does not include a test report; local limits are described as
  exercised but no output is cited.

### Compatibility and product behavior

The record constrains CLI behavior and does not record a profile-format
migration or a user-visible compatibility break. It preserves the API-only
boundary: durable apply stays server-owned and contract-mediated. No capability
is silently removed; the external items are explicitly recorded as outside this
decision.

## 8. Security, privacy and data integrity

Security is the core of this record. Secrets stay out of profiles and automation
tokens are never persisted; automation tokens travel only over loopback or HTTPS;
remote authenticated operations require validated TLS; and C4 device credentials
use Linux user-scoped `systemd-creds` with revocation through the published
endpoint. Trust boundaries are explicit: untrusted legacy files are read-only,
bounded and never extracted, and the CLI does not adopt credential or role data.
Privacy is protected by not outputting personal row contents. Data integrity is
protected by verifying schema and integrity before apply, by durable server
plan/revision/operation receipts that preserve ambiguous items and repetitions,
and by prohibiting silent destructive replacement.

## 9. Performance, memory and operational implications

The legacy status line records that local limits were exercised, but no
throughput, latency, memory or resource measurement or target is recorded. The
bounded read-only inspection requirement constrains resource use for untrusted
input handling. Apply depends on server plan/revision/operation receipts, so
operator recovery relies on durable server state rather than a local
fire-and-forget operation. No performance claim is made beyond the recorded
bounds.

## 10. Implementation, migration and recovery

Implemented as recorded: local schema-1 integrity verification is read-only
(unsigned manifest, checksums and counts, observed schemas and evidence links);
C3 automation tokens come from the environment or a private file, travel only
over loopback or HTTPS and are never persisted; and C4 device login stores a
scoped credential with Linux user-scoped `systemd-creds` and revokes it through
the published endpoint. Browser approval, non-Linux storage, account mapping and
apply remain external/C5. Recovery relies on durable server plan, revision and
operation receipts that preserve ambiguous items and intended repetitions; no
silent destructive replace is permitted. The record migrated from
`design/adr/cli/0003-security-and-portability.md` to the canonical flat
directory on 2026-12-05; pre-migration recovery is a Git operation on the
migration change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0026-C01 | Review of profile serialization and sample profile files for secret fields | No credential field is written to a profile | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0026-C02 | TLS and transport review plus negative tests against an unvalidated endpoint | Unvalidated TLS is rejected for authenticated operations | Planned — no execution evidence recorded |
| V03 | ADR-0026-C03 | Review of credential custody and authorization paths | OS protection is used; authorization remains server-side | Planned — no execution evidence recorded |
| V04 | ADR-0026-C04 | Bounded-inspection review and malformed/untrusted archive tests | Inspection stays read-only and no legacy ZIP is extracted | Recorded — the legacy status line states local limits were exercised; no output cited |
| V05 | ADR-0026-C05 | Output review and fixture checks for personal or credential/role leakage | No personal row contents are emitted; no credential/role data is adopted | Planned — no execution evidence recorded |
| V06 | ADR-0026-C06 | Schema and integrity verification tests before apply | Corrupt or contradictory input is rejected before apply | Planned — no execution evidence recorded |
| V07 | ADR-0026-C07 | Review of server plan/revision/operation receipt handling | Ambiguous items and intended repetitions are preserved | Planned — no execution evidence recorded |
| V08 | ADR-0026-C08 | Review of replace paths and conflict handling | No silent destructive replace occurs | Planned — no execution evidence recorded |
| V09 | ADR-0026-C09 | Review and tests of the schema-1 verification command | Verification performs no mutation | Planned — no execution evidence recorded |
| V10 | ADR-0026-C10 | Review of token sources and persistence; transport checks | Tokens come from environment or private file and are never persisted | Recorded — legacy record states the behavior; no test output cited |
| V11 | ADR-0026-C11 | Credential-store and revocation tests on a Linux systemd host | Credential is stored with user-scoped `systemd-creds` and revoked via the published endpoint | Planned — no execution evidence recorded |

The legacy record cites no test output or review artifact; the "Recorded" entries
reflect statements in the legacy text, not independently reproduced evidence. No
constraint is claimed as Passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0024](0024-api-only.md) | Applies the API-only boundary to credential handling, inspection and apply |
| Related | [ADR-0028](0028-legacy-schema-verification.md) | The read-only schema-1 verification that this record requires in more detail |
| Related | [ADR-0030](0030-device-auth-and-credential-store.md) | Implements the C4 device grant and `systemd-creds` credential lifecycle referenced here |
| Reference | [ADR-0010](0010-native-authentication.md) | Upstream native authentication and credential separation inherited by this record |
| Reference | [ADR-0011](0011-query-and-user-state.md) | Upstream canonical user state inherited by this record |
| Reference | [ADR-0012](0012-operations-and-delivery.md) | Upstream durable operations inherited by this record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

The legacy status line cited upstream ADRs 0004–0006 in the former API sequence.
Their canonical equivalents are ADR-0010, ADR-0011 and ADR-0012 respectively;
the legacy identifiers remain in `legacy_ids` for reference only.

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: inherited behavioral constraints; local limits exercised | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0026 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the behavioral constraints are preserved exactly, and the "local limits
exercised" statement is reported as recorded rather than re-verified.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0026). Resolving that gap requires a separate owner
  confirmation or durable approval artifact.
- C5 apply remains server-authoritative and external to this record; browser
  approval, non-Linux credential storage and account mapping remain external.
- No test output is cited for the constraints; verification is Planned or
  Recorded, never Passed.
