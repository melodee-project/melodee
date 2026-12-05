---
id: ADR-0012
title: "Durable operations and a practical development cycle"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - admin-ui
  - cli
categories:
  - operations
  - jobs
  - delivery
  - testing
summary: "Durable PostgreSQL-backed jobs and schedules with administrative controls, container-first operations and fast everyday tests."
date_recorded: "2026-11-28"
date_proposed: null
date_accepted: "2026-11-28"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0014
refines: []
related_adrs:
  - ADR-0014
  - ADR-0021
legacy_ids:
  - "api/0006"
  - "design/adr/api/0006-operations-and-delivery.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0012. The 0.2.0 amendment by ADR-0014 is recorded reciprocally."
---

# ADR 0012 — Durable operations and a practical development cycle

## 1. Context and problem statement

The service must process a large collection without impairing playback. Operators
need useful progress, failure reasons, resource controls, notifications and
recovery. The previous 45-minute normal testing cycle is unacceptable. The new
Rust test environment is replaceable; the C# source remains protected.

Two problems are combined here because they constrain each other. Operations:
long-running ingestion and maintenance must survive restarts, expose progress and
failure reasons, be controllable by an operator and recover without guesswork.
Development cycle: if the ordinary test cycle takes 45 minutes, correctness work
stops being routine, so the test strategy is an architectural commitment rather
than a team preference. The C# source is the reference implementation and must
remain protected during the transition.

This record is the baseline 0.1.0 direction (decision register D01 and D25–D29)
dated 2026-11-28, extended by a 0.2.0 amendment. It is a legacy record migrated to
the flat ADR repository; its original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Process a large collection without impairing playback | Recorded context in this ADR | Concurrency and resource limits are architectural, not tuning |
| Operators need progress, failure reasons, resource controls, notifications and recovery | Recorded context in this ADR | Every job type needs administrative controls and durable state |
| The previous 45-minute normal testing cycle is unacceptable | Recorded context in this ADR | Fast everyday tests are separated from heavy suites |
| The Rust test environment is replaceable; the C# source remains protected | Recorded context in this ADR | Cutover is staged and historical sources are preserved |
| Work must survive restart and retry | Recorded decision in this ADR | Jobs and schedules are durable and effects are idempotent |
| Notifications must be available in the core product | Recorded decision in this ADR | In-app, SMTP and Telegram are in Core; webhooks are backlog |
| Backup must cover authoritative state, including protected objects | Recorded consequences in this ADR | Backup scope includes the database, object revisions and pending work |
| Operational and reporting data need capture and retention rules | [ADR-0014](0014-reporting-by-design.md) | 0.2.0 amendment: reporting capture, retention and workload qualification |

## 3. Alternatives considered

The original record states its decision and consequences directly; it does not
tabulate options. The alternatives below are the ones its recorded context and
decision text exclude, with dispositions attributed to the recorded decision.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Use an external queue or scheduler service for jobs | Mature job tooling | Adds a broker/runtime dependency the repository explicitly avoids; durability and recovery split across services | Rejected: embedded PostgreSQL-backed work and schedules |
| Keep the 45-minute normal test cycle and rely on release-time testing | Fewer fast tests to maintain | Correctness work stops being routine, as recorded in the context | Rejected: fast unit tests are separated from heavy suites |
| Expose only a global job toggle without per-type controls | Simple operator surface | Cannot drain one job type while others run; no safe resource control | Rejected: per-type concurrency with global and resource limits |
| Treat a successful small demo as delivery evidence | Early visible progress | Does not satisfy the committed production feature set | Rejected: delivery is end-to-end slices against the acceptance register |
| Delay notifications and operational procedures until after ingestion works | Focus on core processing | Operators cannot diagnose or recover unattended ingestion | Rejected: in-app, SMTP and Telegram plus backup/restore/upgrade are part of the decision |

## 4. Decision

The recorded decision is:

1. Use embedded durable PostgreSQL-backed work and schedules, with idempotent
   effects, bounded retention and administrative controls for every job type.
2. Enforce per-type concurrency together with global and resource limits.
3. A lowered limit drains work safely; zero pauses new claims.
4. Provide in-app, SMTP and **Telegram in Core**; keep **Webhooks in backlog**.
5. Deliver container-first installation, typed configuration, secret handling,
   logs/metrics, health, backup, restore and upgrade procedures.
6. Separate fast unit tests from integration, security, media, client-contract,
   scale and soak suites.
7. Deliver the greenfield architecture in end-to-end slices and preserve
   historical sources through staged cutover.

The 0.2.0 amendment by [ADR-0014](0014-reporting-by-design.md) governs source
reporting capture, retention and report workload qualification. Quality
reassessment and reporting jobs obey the same per-type, global and resource
controls defined here.

Explicitly unchanged: the C# source remains protected and is not rewritten from
this repository as part of the decision.

## 5. Rationale

Recorded rationale, taken from the context: the service must process a large
collection without impairing playback, operators need progress, failure reasons,
resource controls, notifications and recovery, the previous 45-minute normal
testing cycle is unacceptable, and the new Rust test environment is replaceable
while the C# source remains protected.

Inferred from the recorded decision text: embedding durable work in PostgreSQL
avoids a second stateful service to operate and keeps job state consistent with
catalog state; per-type limits with global and resource limits are what let one
heavy job type be drained without stopping the system; idempotent effects are
required because leases and retries do not prove a previous attempt had no
effect; and separating fast tests from heavy suites is the only way to make
correctness work routine within an acceptable cycle.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0012-C01 | Jobs and schedules MUST be durable and PostgreSQL-backed within the API; the decision MUST NOT introduce an external broker or scheduler service. | V01 |
| ADR-0012-C02 | Every job effect MUST be idempotent and retention MUST be bounded. | V02 |
| ADR-0012-C03 | Every job type MUST expose administrative controls, including progress and failure reasons. | V03 |
| ADR-0012-C04 | Per-type concurrency MUST be enforced together with global and resource limits; a lowered limit MUST drain safely and zero MUST pause new claims. | V04 |
| ADR-0012-C05 | In-app, SMTP and Telegram notifications MUST be part of Core; webhooks remain backlog and MUST NOT be claimed as delivered. | V05 |
| ADR-0012-C06 | Installation MUST be container-first with typed configuration, secret handling, logs/metrics, health, backup, restore and upgrade procedures. | V06 |
| ADR-0012-C07 | Fast unit tests MUST be separated from integration, security, media, client-contract, scale and soak suites. | V07 |
| ADR-0012-C08 | Delivery MUST proceed in end-to-end slices, and historical sources MUST be preserved through a staged cutover. | V08 |
| ADR-0012-C09 | Backups MUST include the database and authoritative object revisions, including protected authentication objects and pending sole-copy work. | V06 |
| ADR-0012-C10 | Recovery and performance claims MUST be backed by rehearsals and measurements; a successful small demo MUST NOT be reported as production delivery. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Work survives restart and retry, so a long ingest does not have to be restarted
  from scratch after a process failure.
- Operators get progress, failure reasons and per-type controls for every job
  type, including safe draining and pausing.
- Notification options exist in the core product without an external service
  requirement.
- Container-first operations make installation, upgrade, backup and restore
  repeatable rather than improvised.
- A fast everyday test cycle makes correctness work routine, and heavy suites
  still run for release qualification.

### Negative consequences and risks

- Lease expiry does not prove physical work stopped, so resource accounting and
  stale-owner protection must remain sound; a mistake can double-process work.
- Job state in PostgreSQL couples operational load to the main database.
- Backups include the database and authoritative object revisions, including
  protected authentication objects and pending sole-copy work, which makes
  backup scope and restore order load-bearing.
- Webhooks remain backlog, so integrations depending on them are not satisfied.
- Recovery and performance claims require rehearsals and measurements, which
  costs time; a successful small demo does not satisfy the committed production
  feature set.

### Compatibility and product behavior

The decision is operational but product-visible: progress, failure reasons,
notifications and recovery behavior are part of the operator experience. In-app,
SMTP and Telegram are in Core; webhooks are explicitly backlog and must not be
represented as available. The 0.2.0 amendment routes reporting and quality
reassessment jobs through the same controls. Bounded evaluation sessions proposed
in [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) would run under these
job controls if accepted.

## 8. Security, privacy and data integrity

Job controls are also a safety control: without per-type and global limits, a
reprocessing job could impair playback or exhaust storage. Stale-owner protection
prevents an expired worker from committing after a newer attempt, and idempotent
effects prevent duplicated catalog state. Backup handling includes protected
authentication objects, so backup media must be treated as credential-bearing
material and must not include secrets in plaintext configuration or committable
files. Typed configuration and explicit secret handling keep credentials out of
the repository. Notification channels send operational content, so recipients and
message content must respect the privacy boundary defined for reports in
[ADR-0014](0014-reporting-by-design.md).

## 9. Performance, memory and operational implications

The record is explicitly about operational behavior. Recorded commitments:
per-type concurrency with global and resource limits, bounded retention, and a
drain/pause model that protects playback. No throughput or latency measurements
are recorded, and the record states that recovery and performance claims require
rehearsals and measurements. Scale and soak suites exist as a separate layer, so
performance qualification is a planned measurement rather than an assertion.
Observability (logs, metrics, health) is part of the delivered operations surface.
Validation items V13, V16–V17, V19–V21 track these claims and are open in the
register.

## 10. Implementation, migration and recovery

Detailed contracts are
[api/design/architecture/05-jobs-and-operations.md](../../api/design/architecture/05-jobs-and-operations.md),
[api/design/IMPLEMENTATION.md](../../api/design/IMPLEMENTATION.md) and
[api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md).
Implementation must provide durable job and schedule persistence, idempotent
effects, bounded retention, administrative controls, concurrency and resource
limits, in-app/SMTP/Telegram notifications, and the container-first operations
surface with backup, restore and upgrade procedures.

Migration preserves historical sources through a staged cutover and keeps the C#
source protected; no destructive conversion is authorized. Recovery covers
restart, lease expiry and interrupted work: because lease expiry does not prove
physical work stopped, recovery must rely on effect identity and stale-owner
fencing rather than on the lease alone. This record was migrated on 2026-12-05
with its substance unchanged; recovery of the pre-migration document is a Git
operation on the migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0012-C01 | Runtime and dependency review of the job subsystem | Durable PostgreSQL-backed work with no external broker or scheduler | Review; planned |
| V02 | ADR-0012-C02 | Retry and duplicate-delivery tests on representative jobs | One effect per attempt identity; retention stays bounded | Planned; validation V13 |
| V03 | ADR-0012-C03 | Administrative surface review and job-control API tests | Every job type exposes progress, failure reason and controls | Planned; acceptance A41–A54 |
| V04 | ADR-0012-C04 | Concurrency tests with lowered limits and zero | Lowered limits drain safely; zero pauses new claims; playback stays unimpaired | Planned; validation V19 |
| V05 | ADR-0012-C05 | Notification channel tests for in-app, SMTP and Telegram; scope review for webhooks | Core channels work; webhooks are not represented as delivered | Planned |
| V06 | ADR-0012-C06, C09 | Installation, backup, restore and upgrade rehearsal on disposable infrastructure | Documented procedures reproduce a working system including protected objects | Planned; validation V16–V17 |
| V07 | ADR-0012-C07 | Gate layout review and timing of the fast suite | Fast unit tests are separate from heavy suites | Planned; validation V20–V21 |
| V08 | ADR-0012-C08, C10 | End-to-end slice review and staged-cutover rehearsal | Slices are delivered end to end; claims are backed by rehearsal and measurement | Planned; acceptance A41–A54 |

The original record cites validation V13, V16–V17 and V19–V21 and acceptance
A41–A54. Those items are open or partial in the migrated register; no check is
reported as passed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amended by | [ADR-0014](0014-reporting-by-design.md) | 0.2.0 amendment: source reporting capture, retention and report workload qualification |
| Related | [ADR-0014](0014-reporting-by-design.md) | Reporting facts and aggregates are captured through this operational model |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Proposed bounded evaluation sessions would rely on these job controls and limits |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Ingestion work runs under these durable job and resource controls |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Embedded PostgreSQL job state honors the database boundary |
| Requirement | [api/design/architecture/05-jobs-and-operations.md](../../api/design/architecture/05-jobs-and-operations.md) | Jobs and operations contract |
| Requirement | [api/design/IMPLEMENTATION.md](../../api/design/IMPLEMENTATION.md) | Implementation sequencing |
| Requirement | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance register, including A41–A54 |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V13, V16–V17 and V19–V21 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Baseline 0.1.0 direction, decision register D01 and D25–D29 |
| 2026-11-28 | Accepted | Not preserved | The pre-migration index reported this date; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0012 |
| 2026-11-29 | Amended by ADR-0014 (0.2.0) | Not preserved | Reporting capture, retention and report workload qualification added |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The missing original approval provenance requires a separate owner
confirmation or durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted operational and
delivery direction. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0012).
- Webhooks are backlog and are not delivered by this decision.
- Recovery and performance claims still require rehearsals and measurements;
  none are recorded here.
- Validation V13, V16–V17 and V19–V21 and acceptance A41–A54 have no recorded
  execution evidence in this record.
- The staged cutover from the C# source is governed by its own sequencing and is
  not complete merely because this record is Accepted.
