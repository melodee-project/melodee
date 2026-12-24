---
id: ADR-0106
title: "Curation reference identity and collection ownership"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - catalog
  - persistence
  - reporting
  - reconciliation
summary: "Durable Curation references, one-to-many targets, reversible merge and split, catalog-link repointing, completeness-coupled collection state, preferences and coalesced reconciliation."
date_recorded: "2026-12-24"
date_proposed: "2026-12-24"
date_accepted: "2026-12-24"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction in the 2026-12-24 session authorizing Stage S1 of design/curations/AGENT-IMPLEMENTATION-PLAN.md after approving the ratified design/curations/ architecture at commit ab832af."
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-24 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0007
  - ADR-0053
  - ADR-0072
  - ADR-0074
  - ADR-0086
related_adrs:
  - ADR-0048
  - ADR-0058
  - ADR-0062
  - ADR-0102
  - ADR-0104
legacy_ids: []
qualification: "Accepted 2026-12-24. Implementation and qualification are tracked by stages S2, S3 and S9 of design/curations/AGENT-IMPLEMENTATION-PLAN.md; acceptance of this decision is not a claim that those stages are verified."
---

# ADR 0106 — Curation reference identity and collection ownership

## 1. Context and problem statement

A Curation records an external or personal selection of Releases. The source text
must remain immutable evidence, while the question of which album the source means
is separate from whether the instance owns it. An unowned album has no canonical
Release row in normal catalog use, but it still needs a durable identity that can
be reviewed, merged, exported and later fulfilled.

The existing canonical catalog and Release merge rules make this boundary
load-bearing. Standalone Release merge (ADR-0086) and Artist merge
(ADR-0074) hard-delete the merged-away Release and retain a merge journal, while
administrative catalog deletion (ADR-0048) also removes a Release without a
survivor. A collection link that merely follows a foreign key would therefore
become null in both cases and could not distinguish a moved identity from a
deleted one. Release completeness has similar coupling: ADR-0053 records observed
Track-count shortfalls and ADR-0072 records review-linked Track deletions, so a
Curation must consume those facts rather than invent another completeness rule.

This decision defines the durable reference and collection model that every
Curation import, report, card and reconciliation path uses.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Preserve source rows separately from reference identity and holdings | [PRD](../../design/curations/PRD.md), [MATCHING](../../design/curations/MATCHING.md) | Editions retain immutable evidence; references survive catalog changes |
| Never create phantom Artist, Release or Track rows | ADR-0007, [MATCHING](../../design/curations/MATCHING.md) | Missing identities live only in Curation references |
| One active edition per active Curation; draft and archived lists contribute nothing | [SPEC](../../design/curations/SPEC.md) | Active edition pointer and state are authoritative |
| Merge, split, correction and deletion must preserve Wanted and history | [MATCHING](../../design/curations/MATCHING.md), [ACCEPTANCE](../../design/curations/ACCEPTANCE.md) | Use explicit links, redirects and a merge journal |
| Partial must follow existing completeness and review facts | ADR-0053, ADR-0072 | Couple collection state to those observations, not a new heuristic |
| Collection changes must converge without per-Release ingest jobs | [SPEC](../../design/curations/SPEC.md) | One coalesced, watermark-driven reconciliation job |
| Operators control acquisition, not the catalog | [PRD](../../design/curations/PRD.md) | Preferences and review never mutate media or canonical ownership |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Store only catalog Release IDs on entries | Simple joins | Unowned albums cannot be represented without phantom rows; source changes destroy history | Rejected |
| Store a denormalized title/artist row per entry | No separate reference table | Duplicate albums never consolidate; merge/split and preference history become ambiguous | Rejected |
| Keep a durable reference with optional catalog link, targets and merge journal | Unowned releases, reversible corrections and catalog lifecycle coexist | More tables and an explicit reconciliation path | Selected |
| Infer Partial from a fresh metadata comparison | No coupling to existing tables | Duplicates ADR-0053 and can contradict recorded completeness | Rejected |
| Enqueue one curation job per ingest item | Immediate handling | Contends with ingest bursts and creates unbounded queue growth | Rejected |

## 4. Decision

1. **Durable references.** A reference is an opaque identity with preferred Artist
   and title, optional original year and kind, disambiguation, verified identifiers,
   redirects and revisions. It is not a playable catalog entity. Entries and
   references are distinct: an edition entry retains the publisher's Artist,
   title, year, rank label, tier and excerpt, while a confirmed entry target points
   at one reference (or, for an approved combined-entry split, an ordered set of
   reference targets).
2. **Immutable published evidence.** A published edition and its entries are
   immutable. Corrections attach reviewed decisions or produce a new edition. A
   Curation has at most one active edition, belongs to one source, and has a
   revision-checked state of draft, active or archived.
3. **Reviewed identity.** Operator decisions and acyclic redirects take priority.
   Durable negative candidate decisions survive refresh. Merge retains source
   history, collapses duplicate memberships for counting and records a journal of
   allocations so a later reference split can assign memberships, links and
   preferences to successors without replaying an ambiguous text match.
4. **Catalog links are separate from references.** A link records an optional
   canonical Release, the last observed Release public ID, origin, compatibility
   and verification facts. A merge repoints the link to the surviving Release
   synchronously in the merge transaction, deduplicating overlapping links before
   the source row is deleted. A true catalog deletion unlinks it and leaves the
   reference, edition evidence and preference history intact. Reconciliation
   distinguishes the two outcomes from the merge journal and the retained last
   Release identity.
5. **Collection status is derived, not stored as ownership.** States are
   `in_library`, `partial`, `missing`, `unavailable`, `unresolved` and `ambiguous`.
   `partial` is coupled to ADR-0053 Track-count shortfalls and ADR-0072
   review-linked Track deletions. Unknown completeness remains unverified unless a
   strict policy is selected. A transient storage failure retains the last good
   observation and a stale indicator until confirmed.
6. **Qualification policies are explicit.** Instance defaults and scoped overrides
   cover compilations, live albums, soundtracks, box sets, Various Artists,
   Virtual Releases, editions and strict completeness. Policy preview shows old and
   new outcomes before a revision-checked save.
7. **Preferences are shared collection facts.** Neutral, Wanted and Ignored attach
   to references, not matches or scores. Ignore hides acquisition candidates but
   leaves true counts, memberships and Acclaim unchanged. Wanted is fulfilled only
   when all active requirements qualify, records one fulfillment event and is not
   silently restored after a later loss.
8. **Reconciliation is coalesced.** Committed ingest, correction, merge, split,
   deletion, preference and policy changes advance a watermark and request one
   durable reconciliation job. The worker reads current authoritative state and
   ignores duplicate or stale triggers. First completion and fulfillment
   notifications are deduplicated by subject and event.

## 5. Rationale

The model separates three facts that fail differently: what the source printed,
what album the source means, and what this library holds. Keeping those layers
separate permits imports and reports to work without pretending that every
identified album exists in the catalog, while preserving operator decisions and
historical evidence through the catalog's hard-delete lifecycle. Coupling Partial
to existing completeness observations avoids a second competing definition of a
short release. A coalesced watermark job makes reconciliation proportional to
changes rather than ingest volume.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0106-C01 | Unowned or missing identities MUST live in Curation references and entry targets; they MUST NOT create Artist, Release or Track rows. | V01 |
| ADR-0106-C02 | A Curation MUST have at most one active edition belonging to it; published editions and entries MUST remain immutable, with unique positive positions and preserved published rank semantics. | V02 |
| ADR-0106-C03 | References MUST support confirmed targets, approved one-to-many subposition targets, acyclic redirects and durable rejected candidates; duplicate reference memberships in one Curation MUST contribute at most one score and one collection target. | V03 |
| ADR-0106-C04 | Release merge and Artist-merge Release consolidation MUST synchronously repoint affected catalog links before deleting the source; catalog deletion MUST unlink without deleting references, edition evidence or preferences. | V04 |
| ADR-0106-C05 | `partial` MUST derive from existing completeness/review facts; unknown completeness and transient storage failures MUST NOT be reported as confirmed availability or confirmed absence. | V05 |
| ADR-0106-C06 | Qualification policies and preferences MUST be revision-checked, previewable and actor-audited; policy changes MUST NOT rewrite Acclaim or historical reports. | V06 |
| ADR-0106-C07 | A Wanted reference MUST be fulfilled only when every applicable active requirement qualifies; Ignore MUST NOT alter true counts or Acclaim. | V07 |
| ADR-0106-C08 | Ingest and catalog mutations MUST coalesce through a single durable reconciliation watermark/job rather than per-Release jobs, and duplicate or out-of-order triggers MUST be idempotent. | V08 |
| ADR-0106-C09 | First completion and fulfillment notifications MUST be recorded once per edition/transition/subject and MUST NOT be fabricated by a later repair. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Unowned albums are first-class report rows without contaminating the catalog.
- Merge, deletion, correction and split outcomes are explainable and reversible
  without losing source evidence or preferences.
- Completion and history have one definition grounded in existing catalog facts.

### Negative consequences and risks

- More relational state and explicit workflows than a title/Artist text table.
- Merge/split and policy changes require careful transaction and audit handling.
- Reconciliation must be observable and repairable after missed or replayed events.

### Compatibility and product behavior

This is additive under `/api/v1`. It introduces no listener capability and no
change to media, playback, ingestion acceptance or existing catalog ownership. It
reuses ADR-0102's no-step-up rule for catalog-curation mutations while preserving
browser origin, CSRF and capability checks. Existing imports, reports and clients
that do not use Curation are unchanged.

## 8. Security, privacy and data integrity

All reads, counts, caches, cards, exports and candidate suggestions authorize
before resolving hidden resources. Shared preferences and reference evidence are
audited with actor, revision and sanitized changes. Merge and split prevent cycles,
require current revisions and reject stale decisions without partial writes.
Imported configuration is descriptive and cannot grant access or trust. Reference
state never includes credentials or signed source URLs. Catalog links cannot mark
an album available without a valid qualifying Release and policy outcome.

## 9. Performance, memory and operational implications

References, targets, redirects and links are indexed in both directions, and
reconciliation is driven by a monotonic watermark so ingestion can commit without
waiting for curation work. Target creation is serialized where uniqueness could
race. Reports aggregate distinct references without per-row queries. Scheduled
repair can rebuild links and states without creating scores, notifications or
history for unchanged facts. The scale obligation and measured targets are those
in [OPERATIONS](../../design/curations/OPERATIONS.md) and T20.

## 10. Implementation, migration and recovery

Additive migrations after `0123` create the reference, target, link, collection,
preference, progress and reconciliation structures. Every migration is registered
manually in the API migration runner; no binary database columns are permitted.
Existing catalog merge and deletion transactions are changed in the same
increment, with database foreign keys, service checks and transaction tests. A
failed merge, split or reconciliation leaves the prior coherent state available.
A full repair is cancellable and resumable, and a backup/restore rebuild must
recover derived observations without changing media. Runtime work is tracked by
the approved implementation stage ledger.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0106-C01 | Database-backed import/matching tests with unowned references | No new Artist/Release/Track rows; references remain reviewable and exportable | Planned |
| V02 | ADR-0106-C02 | Schema and publication/edition tests | One active edition; immutable entries; unique positions and preserved rank/tier semantics | Planned |
| V03 | ADR-0106-C03 | Merge/split/redirect/rejection tests | Acyclic redirects, durable rejection decisions and deduplicated membership counts | Planned |
| V04 | ADR-0106-C04 | Standalone Release merge, Artist merge and deletion tests | Links follow the survivor or unlink cleanly; history and preferences survive | Planned |
| V05 | ADR-0106-C05 | Completeness, missing-Track and storage-failure tests | Partial follows existing facts; unknown and transient outcomes remain labelled | Planned |
| V06 | ADR-0106-C06 | Policy preview/apply and preference authorization tests | Revision-checked audited changes with no score rewrite | Planned |
| V07 | ADR-0106-C07 | Wanted/Ignored fulfillment and loss tests | Exactly one qualifying fulfillment; true counts and Acclaim unchanged | Planned |
| V08 | ADR-0106-C08 | Ingest burst and duplicate/out-of-order reconciliation tests | One coalesced job; convergence without duplicate work | Planned |
| V09 | ADR-0106-C09 | Notification replay and repair tests | One event per transition; no fabricated history | Planned |

The implementation is not yet verified. Evidence will be placed in the acceptance
ledger and application test suites identified by the implementation plan.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0007](0007-canonical-catalog.md) | Preserves canonical catalog ownership while adding non-playable references |
| Refines | [ADR-0053](0053-release-completeness-report.md) | Uses recorded completeness observations for `partial` |
| Refines | [ADR-0072](0072-review-queue-linked-track-deletion.md) | Uses review-linked Track deletion incompleteness |
| Refines | [ADR-0074](0074-artist-merge-with-release-mapping.md), [ADR-0086](0086-standalone-release-merge.md) | Adds synchronous catalog-link repointing to existing merge lifecycles |
| Related | [ADR-0048](0048-administrative-catalog-deletion.md) | Deletion unlinks without deleting Curation history |
| Related | [ADR-0058](0058-release-edition-folding.md), [ADR-0062](0062-extended-release-edition-folding.md) | Authoritative canonical Release matching and edition folding |
| Related | [ADR-0104](0104-local-musicbrainz-postgresql-mirror.md) | Optional identity corroboration; core matching remains offline |
| Requirement | [PRD](../../design/curations/PRD.md), [MATCHING](../../design/curations/MATCHING.md), [SPEC](../../design/curations/SPEC.md) | Product and technical source for the model |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-24 | Proposed and accepted | Project owner | Direct owner instruction authorizing Stage S1 of the implementation plan for the architecture ratified at `ab832af`; this record is new and additive |

The owner instruction selects the architecture for this work. Acceptance records
that direction; it does not assert that implementation, tests or production
qualification have already passed.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It is a new owner-authorized direction.
Implementation decisions about exact table names, index names and internal job
payloads remain bounded implementation choices within this record. Verification,
performance qualification and any residual gaps are tracked in the implementation
stage ledger and completion report.
