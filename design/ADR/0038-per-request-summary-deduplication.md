---
id: ADR-0038
title: "Per-request summary deduplication for dynamic playlist protocol lists"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - playlists
  - performance
summary: "Allows one bounded summary evaluation per distinct normalized definition signature within a single compatibility list request, with an enforced SQL deadline."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in session on 2026-12-05 approving the recommended DP-09 direction: per-request summary deduplication by normalized signature, a forced summary deadline and the existing 200-definition list bound, with an explicit timeout rather than partial or zero results."
status_authority: "Project owner"
status_reference: "Owner instruction in session on 2026-12-05 approving the recommended DP-09 direction."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
  - ADR-0021
related_adrs:
  - ADR-0005
  - ADR-0011
  - ADR-0020
  - ADR-0021
legacy_ids: []
qualification: "Accepted on 2026-12-05. Implementation and the 25/200-definition performance evidence remain in DP-09; no release, publication, production import or external client change is authorized."
---

# ADR 0038 — Per-request summary deduplication for dynamic playlist protocol lists

## 1. Context and problem statement

ADR-0021 requires compatibility list projections to summarize dynamic
definitions without allocating evaluation sessions, using one bounded summary
query. The implemented query builds one ordered, capped branch per definition.
At 40,000 canonical Tracks and cap 100, 25 definitions measured p95 1,503 ms and
200 definitions measured p95 11,775 ms against a 5,000 ms hard budget. The
measured case used 200 identical definitions, so most of the cost was repeated
work with identical semantics rather than a database capacity limit.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| No evaluation session or per-row HTTP request for a list row | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Summary remains a set-based SQL projection |
| Listener state stays partition-scoped to the requesting account | [ADR-0011](0011-query-and-user-state.md), ADR-0021 | No cross-account or durable result cache |
| The configured cap and ordering are honored | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md), ADR-0021 | Grouping must include order, cap and predicate identity |
| Explicit timeout instead of partial or zero success | ADR-0021 and plan §5.5 | SQL deadline must be enforced |
| 200-definition protocol list bound remains | ADR-0021 and plan §9.2 | Deduplication reduces cost; it does not widen the list |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Cross-request/global summary cache | Cheap repeat reads | Cross-account leakage, invalidation and new storage | Rejected: violates ADR-0021 |
| Approximate or unordered count/duration | Cheapest query | Changes counting and selection semantics | Rejected |
| Lowering caps or page sizes | Bounded work | Weakens accepted product behavior | Rejected |
| Per-definition parallel SQL outside the one-query contract | More parallelism | Unbounded concurrency and no recorded authorization | Rejected |
| One summary evaluation per distinct normalized signature per request | Removes repeated identical work, no new cache | Distinct signatures still pay per-branch cost | Selected |

## 4. Decision

Within one compatibility list request, dynamic definitions are grouped by the
normalized signature `(compiled predicate SQL, result order, maxTracks,
exclusion mode)`. Each group is evaluated once with one server-generated seed
and its capped ordered selection, and the resulting count and known duration are
reused for every definition in that group. Implementations MUST:

1. keep the projection request-scoped: no durable, cross-request or
   cross-account summary cache;
2. keep the existing account partitioning and the 200-definition list bound;
3. enforce an SQL statement deadline (3,000 ms) and fail explicitly with the
   existing timeout error rather than returning zero, an incomplete success or
   partial rows;
4. preserve the configured order and cap for every distinct signature;
5. treat a list summary as a point-in-time projection, not a promise about the
   sequence a later opened playlist receives.

## 5. Rationale

Identical definitions have identical capped counts and equivalent duration
summaries by construction. Evaluating them once removes duplicated scans while
preserving the privacy, scope and cap rules. Definitions with distinct predicates
or policies remain separate branches, so no semantic shortcut is introduced.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0038-C01 | Deduplicate only identical normalized signatures within one request. | Signature unit/service test |
| ADR-0038-C02 | No cross-request, cross-account or durable summary cache. | Code review and integration test |
| ADR-0038-C03 | Keep account partitioning and the 200-definition list bound. | Compatibility list test |
| ADR-0038-C04 | Enforce the SQL deadline and return the documented timeout, never zero/partial success. | Timeout/fault test |
| ADR-0038-C05 | Preserve order, cap and exclusion mode per distinct signature. | Plan/signature assertion |

## 7. Consequences and trade-offs

### Positive consequences

Duplicate-heavy lists become dramatically cheaper; identical templates show
consistent point-in-time summaries; no new storage or cache lifecycle.

### Negative consequences and risks

Definitions with genuinely distinct predicates still pay per-branch cost; a
catalog of 200 distinct expensive definitions may still time out and must be
reported as a bounded overload, not a normal-load success. A forced SQL deadline
adds an explicit failure mode clients must already handle under ADR-0021.

### Compatibility and product behavior

No stored data, API schema or membership semantics change. Protocol list rows may
show the same point-in-time duration for identical definitions in one request,
which is correct for a projection; opened playlists still start their own
session and may shuffle differently. The 200-definition list bound is unchanged.

## 8. Security, privacy and data integrity

The summary query remains bound to the requesting account id; no definition
content, listener rating or result Track id is logged or cached. Grouping happens
in memory for one request and does not cross the account boundary.

## 9. Performance, memory and operational implications

The union branch count becomes the number of distinct signatures rather than the
number of definitions. Memory remains bounded by the 200-definition list and the
existing result rows. The SQL deadline provides a hard upper bound; no new
service, table or background job is introduced.

## 10. Implementation, migration and recovery

No migration is required. `bounded_summaries` groups targets by signature, emits
one branch per group, applies `SET LOCAL statement_timeout = '3000ms'`, maps the
PostgreSQL timeout to the existing evaluation timeout error, and fans the group
summary out to every member definition. Rolling back restores the per-definition
query without data change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0038-C01 | `dynamic_playlists` protocol summary test with duplicate/distinct targets | Duplicate definitions share one summary; distinct signatures remain separate | Passed (2026-12-05) |
| V02 | ADR-0038-C02 | Code review and integration test | No summary cache table, process map or cross-account reuse | Planned |
| V03 | ADR-0038-C03, C05 | Compatibility list integration and 40K measurement | Account scoping, order and cap preserved; 200-definition summary 69 ms identical / 29 ms distinct | Passed (2026-12-05) |
| V04 | ADR-0038-C04 | Forced deadline test | `evaluation_timeout`, no zero or partial success | Planned (deadline implemented; forced-overload test pending) |

Test gaps and remaining qualification are recorded in the DP-09 evidence file.
No verification is marked Passed until executed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Preserves requesting-listener scope and capped list semantics |
| Refines | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Narrows summary planning to one evaluation per distinct signature per request; the accepted session, privacy and cache rules are unchanged |
| Related | [ADR-0005](0005-dynamic-playlist-management.md) | Protocol list consumers remain API-only |
| Related | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Result policy and cap remain per definition |
| Evidence | [DP-09 verification](../evidence/dynamic-playlist/2026-12-05-verification.md) | Measured summary budget finding and reruns |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Implementation session | DP-09 25/200-definition summary budget finding |
| 2026-12-05 | Accepted | Project owner | Direct approval: "approved proceed" on the recommended per-request deduplication, deadline and existing list bound |

## 14. As-built reconstruction and outstanding decisions

This is an accepted decision, not a reconstruction. Remaining DP-09 work:
rerun 25/200 measurements, complete contention/Cleanup/fault-window probes,
same-origin HTTPS browser qualification, and external device/corpus
qualification. No production import or release is authorized.
