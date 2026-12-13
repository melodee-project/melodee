---
id: ADR-0014
title: "Statistics and reporting captured at the source"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - admin-ui
  - cli
categories:
  - reporting
  - statistics
  - events
  - retention
summary: "Reportable business facts captured atomically at their source, separated from bounded operational metrics and diagnostic logs."
date_recorded: "2026-11-29"
date_proposed: null
date_accepted: "2026-11-29"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends:
  - ADR-0009
  - ADR-0011
  - ADR-0012
amended_by: []
refines: []
related_adrs:
  - ADR-0009
  - ADR-0011
  - ADR-0012
  - ADR-0022
legacy_ids:
  - "api/0008"
  - "design/adr/api/0008-reporting-by-design.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0014. Historical status is preserved; it amends ADR-0009, ADR-0011 and ADR-0012 as recorded."
---

# ADR 0014 — Statistics and reporting captured at the source

## 1. Context and problem statement

The operator values Catalog size and growth, ingestion performance, duplicate
prevention, quality, playback, charts, storage utilization and system health.
Retrofitting analytics after implementation loses historical data. The earlier
Rust database growth makes indiscriminate event retention unacceptable.

The problem is timing plus discipline. Once a period has passed, missing
milestones and qualified playback evidence cannot be reconstructed; but retaining
every request, cache hit and progress tick as a permanent database row recreates
the growth problem that was already observed. The decision therefore has to fix
what counts as a reportable fact, when it is captured, and what is deliberately
not retained.

This record is the 0.2.0 direction (decision register D35–D37) dated 2026-11-29.
It amends the accepted records for listener statistics, operational data capture
and retention. It is a legacy record migrated to the flat ADR repository; its
original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The operator values Catalog size and growth, ingestion performance, duplicate prevention, quality, playback, charts, storage utilization and system health | Recorded context in this ADR | These are the reportable business areas that must be instrumented |
| Retrofitting analytics after implementation loses historical data | Recorded context in this ADR | Capture is part of every applicable implementation packet from the start |
| Earlier Rust database growth makes indiscriminate event retention unacceptable | Recorded context in this ADR | Retention is bounded and separated by data class |
| Report totals must be defensible | Recorded decision in this ADR; [ACCEPTANCE](../../api/design/ACCEPTANCE.md) A66–A79 | Grain, identity, time, unit, scope and lifecycle are defined per fact |
| Playback evidence must be qualified | Recorded decision in this ADR; [ADR-0011](0011-query-and-user-state.md) | Accepted scrobbles are authoritative; requests and prefetch are not playback |
| Personal reports must be available through consumer clients | Recorded decision in this ADR | API, CLI and Admin reports are authorized surfaces |
| Statistics must live in the existing data stores | Recorded decision in this ADR; [ADR-0008](0008-headless-services-and-storage-boundary.md) | PostgreSQL for structured statistics; filesystem for binary objects |
| Operational workload must not interfere with playback | Recorded consequences in this ADR; [ADR-0012](0012-operations-and-delivery.md) | Report qualification runs under the same resource controls |

## 3. Alternatives considered

The original record lists its rejected alternatives explicitly. They are
preserved here with the recorded reasons.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add reporting after Catalog import is complete | Less early instrumentation work | Cannot recover missing historical milestones or qualified playback evidence | Rejected |
| Retain every cache hit, request and progress tick as a permanent database row | Maximum raw detail | Unnecessary write amplification and growth, which was already observed | Rejected |
| Sum overlapping dimensions, retries or legacy cumulative and event history | Simple totals | Inflates counts and double-counts the same fact | Rejected |
| Treat model acceptance rate as accuracy, or an MQS policy change as physical audio improvement | Convenient narrative | Misleading operational and quality claims | Rejected |
| Reportable facts with defined grain, capture at the source and bounded retention | Defensible totals with controlled growth | Requires per-packet instrumentation discipline and versioned definitions | Selected |

## 4. Decision

The recorded decision is:

1. Define reportable business facts and their grain, identity, time, unit, scope
   and lifecycle as part of every applicable implementation packet.
2. Persist canonical outcomes and durable effect identities atomically with
   relevant metadata; count verified storage effects only after their actual
   completion.
3. Accepted scrobbles remain authoritative listening facts; requests and prefetch
   do not count as playback.
4. Provide compact historical summaries, versioned metric definitions, and
   authorized API/CLI/Admin reports, with personal reports available through
   consumer clients.
5. Separate durable business facts and useful aggregates from bounded
   in-memory/external operational metrics and diagnostic logs.
6. Prefer PostgreSQL for structured statistics and the filesystem for binary
   objects; no mandatory collector or analytics service.
7. Aggregate with replay-safe semantics, coverage and freshness.
8. Do not reconstruct business totals by scraping logs or misrepresent
   resettable counters as lifetime statistics.

This record amends [ADR-0011](0011-query-and-user-state.md) for listener
statistics and [ADR-0012](0012-operations-and-delivery.md) for operational data
capture and retention. Reporting jobs obey the per-type, global and resource
controls defined in ADR-0012.

## 5. Rationale

Recorded rationale, taken from the context and decision text: the operator values
catalog size and growth, ingestion performance, duplicate prevention, quality,
playback, charts, storage utilization and system health; retrofitting analytics
after implementation loses historical data; and the earlier Rust database growth
makes indiscriminate event retention unacceptable.

Inferred from the recorded decision text: capturing reportable facts atomically
with the business event, and counting storage effects only after completion,
prevents totals from drifting away from reality during retries or partial
failures. Separating durable facts from bounded operational metrics keeps the
database growth bounded without losing business history. Replay-safe aggregation
with stated coverage and freshness is what allows a report to be trusted rather
than merely presented.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0014-C01 | Every applicable implementation packet MUST define its reportable business facts with grain, identity, time, unit, scope and lifecycle. | V01 |
| ADR-0014-C02 | Canonical outcomes and durable effect identities MUST be persisted atomically with relevant metadata; verified storage effects MUST be counted only after actual completion. | V02 |
| ADR-0014-C03 | Accepted scrobbles MUST remain authoritative listening facts; requests and prefetch MUST NOT count as playback. | V03 |
| ADR-0014-C04 | Compact historical summaries, versioned metric definitions and authorized API, CLI and Admin reports MUST exist, with personal reports available through consumer clients. | V04 |
| ADR-0014-C05 | Durable business facts and aggregates MUST be separated from bounded operational metrics and diagnostic logs. | V05 |
| ADR-0014-C06 | Structured statistics MUST use PostgreSQL and binary objects MUST use the filesystem; no mandatory collector or analytics service may be introduced. | V05 |
| ADR-0014-C07 | Aggregation MUST be replay-safe and MUST report coverage and freshness. | V06 |
| ADR-0014-C08 | Business totals MUST NOT be reconstructed by scraping logs, and resettable counters MUST NOT be presented as lifetime statistics. | V03 |
| ADR-0014-C09 | Reports MUST identify canonical grain, units, policy, occurrence windows, missing or unknown coverage, actual versus estimated storage savings, and permissions. | V04 |
| ADR-0014-C10 | Retention MUST preserve necessary history and correction/idempotency evidence. | V07 |
| ADR-0014-C11 | Reports MUST be qualified while playback, cover serving and ingestion compete for resources; no mandatory external telemetry may be required. | V08 |
| ADR-0014-C12 | An MQS policy change MUST NOT be reported as physical audio improvement, and model acceptance rate MUST NOT be reported as accuracy. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Historical milestones and playback evidence exist from the start rather than
  being reconstructed later.
- Totals are defensible because grain, units and coverage are part of the fact
  definition.
- The database stays bounded because operational noise is not retained as
  permanent rows.
- Personal reports reach listeners through consumer clients, not only through
  administration.
- The existing PostgreSQL and filesystem stores suffice, so no new service is
  required.

### Negative consequences and risks

- Instrumentation starts in S0/S1, while report presentation matures in later
  slices, so early reports are incomplete by design.
- Every applicable packet must define its facts, which adds design and review
  work to implementation.
- Retention must preserve correction and idempotency evidence, so retention is
  not a simple age cutoff.
- Reports must be qualified under contention from playback, cover serving and
  ingestion; an unqualified dashboard can be misleading.
- Estimated and actual storage savings must be labelled, or they invite false
  claims.

### Compatibility and product behavior

The amendment adds reporting surface and obligations without removing charts or
listener statistics; it makes the definition of a listening fact explicit.
Personal reports are available through consumer clients, so the CLI and browser
applications participate. It does not require an external telemetry or analytics
service, and it explicitly forbids presenting resettable counters as lifetime
statistics. Community-rating proposals in
[ADR-0022](0022-community-rating-membership.md) depend on this record's privacy
boundary; they are Accepted (2026-12-05) and do not change it.

## 8. Security, privacy and data integrity

Reporting is a privacy-sensitive area because personal listening facts are
involved. Reports are authorized surfaces, personal reports go only to the
consumer's own account, and metric definitions are versioned so a historical
report can be interpreted under the policy that produced it. Integrity controls
are atomic capture, durable effect identities and replay-safe aggregation; these
prevent retries from inflating totals. Resettable counters must not be presented
as lifetime statistics, which is an integrity requirement rather than a
presentation preference. Binary objects remain on the filesystem under
[ADR-0008](0008-headless-services-and-storage-boundary.md). No mandatory external
telemetry is introduced, so listening data does not leave the installation by
default.

## 9. Performance, memory and operational implications

The record is a performance-conscious correction to unbounded event retention:
durable facts and compact aggregates are kept, while cache hits, requests and
progress ticks are not. Instrumentation adds write cost at the source, in
exchange for avoiding later reconstruction. Report generation must be qualified
while playback, cover serving and ingestion compete for resources, and reports
obey the job resource controls from [ADR-0012](0012-operations-and-delivery.md).
Coverage and freshness are part of the output, so a slow or incomplete aggregate
is visible rather than silently stale. Validation items V25–V27 track reporting
evidence; they are open or partial in the register.

## 10. Implementation, migration and recovery

The detailed contract is
[api/design/architecture/10-statistics-and-reporting.md](../../api/design/architecture/10-statistics-and-reporting.md).
Implementation must instrument the defined facts per packet, persist outcomes and
effect identities atomically, keep scrobbles authoritative, expose authorized
API/CLI/Admin reports with versioned definitions, separate durable facts from
operational metrics, aggregate replay-safely with coverage and freshness, and
label estimated versus actual storage effects.

Migration must not fabricate historical coverage that was never captured; missing
periods are reported as missing rather than estimated silently. Retention must
preserve correction and idempotency evidence so a corrected total remains
explicable. This record was migrated on 2026-12-05 with its substance unchanged;
recovery of the pre-migration document is a Git operation on the migration
commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0014-C01 | Packet review against the reporting fact checklist | Each applicable packet defines grain, identity, time, unit, scope and lifecycle | Planned; validation V25 |
| V02 | ADR-0014-C02 | Injected failure and retry during publication and counting | Outcomes and effect identities commit atomically; storage effects count only on completion | Planned; acceptance A66–A79 |
| V03 | ADR-0014-C03, C08 | Compare scrobbles, requests and prefetch against reported playback totals | Only accepted scrobbles count; logs do not reconstruct totals; counters are labelled | Planned; validation V25 |
| V04 | ADR-0014-C04, C09 | Report rendering review across API, CLI and Admin; personal report access | Reports exist with grain, units, policy, windows, coverage and permissions | Planned; acceptance A66–A79 |
| V05 | ADR-0014-C05, C06 | Data-class and retention review; dependency review | Durable facts and bounded metrics are separated; no external collector required | Review; planned |
| V06 | ADR-0014-C07 | Replay the same aggregate input twice; inspect coverage and freshness fields | Totals are identical; coverage and freshness are reported | Planned; validation V26 |
| V07 | ADR-0014-C10 | Retention review including correction and idempotency evidence | Necessary history and correction evidence survive retention | Planned |
| V08 | ADR-0014-C11 | Report generation while playback, covers and ingestion are active | Reports complete under contention and are qualified | Planned; validation V27 |
| V09 | ADR-0014-C12 | Wording and metric review of quality and model statistics | No policy change is presented as physical improvement; no acceptance rate is presented as accuracy | Review; planned |

The original record cites validation V25–V27 and acceptance A66–A79. Those items
are open or partial in the migrated register; no check is reported as passed
here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0009](0009-storage-and-ingestion.md) | Requires source outcome/timing capture as part of the storage and ingestion decision |
| Amends | [ADR-0011](0011-query-and-user-state.md) | Adds canonical listening and statistical data capture and report coverage/privacy |
| Amends | [ADR-0012](0012-operations-and-delivery.md) | Adds operational data capture and retention rules and report workload qualification |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Source outcome and timing facts are captured by the ingestion pipeline |
| Related | [ADR-0011](0011-query-and-user-state.md) | Listener state and playlists that statistics describe |
| Related | [ADR-0012](0012-operations-and-delivery.md) | Job resource controls under which reporting runs |
| Related | [ADR-0022](0022-community-rating-membership.md) | Proposed consent-based rating membership relies on this record's privacy boundary |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Statistics in PostgreSQL and binary objects on the filesystem |
| Requirement | [api/design/architecture/10-statistics-and-reporting.md](../../api/design/architecture/10-statistics-and-reporting.md) | Detailed statistics and reporting contract |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V25–V27 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A66–A79 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | 0.2.0 direction, decision register D35–D37 |
| 2026-11-29 | Accepted | Not preserved | The pre-migration index reported this date; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0014 |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The amendments to [ADR-0011](0011-query-and-user-state.md) and
[ADR-0012](0012-operations-and-delivery.md) are recorded reciprocally. The
missing original approval provenance requires a separate owner confirmation or
durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted reporting
direction. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0014).
- Report presentation matures in later slices; this record does not claim the
  reports exist.
- Qualification under resource contention is required and not yet evidenced.
- Validation V25–V27 and acceptance A66–A79 have no recorded execution evidence
  here.
- Legacy cumulative counts and detailed events still require the overlap
  reconciliation named in [ADR-0011](0011-query-and-user-state.md).
