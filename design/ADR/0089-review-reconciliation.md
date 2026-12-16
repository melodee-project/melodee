---
id: ADR-0089
title: "Open reviews are re-evaluated against current ingestion code and close when the source ingests"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "review-queue"
  - "background-processing"
  - "ingestion"
summary: "A bounded reconciliation job re-runs ingestion for open review sources so extractor improvements (e.g. ADR-0085 year discovery) and operator media edits heal stale cases automatically; a successful ingest closes the source's open reviews."
date_recorded: "2026-12-15"
date_proposed: "2026-12-15"
date_accepted: "2026-12-15"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-15 session: 'yes draft ADR and then proceed to fully and completely implement. I want you to implement the fix, then manually (or directly) update prod binary to see it work. I do not want to create a release until we see a significant decrease in the number of release_year missing flagged open reviews.' Direction selected: improve periodic reconciliation (option B) with close-on-success over a version-stamped one-shot (option C)."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-15 session (same instruction): 'why not improve B so C isn't needed? Seems like that would be more robust and as the user edits media would be found and ingested on next run automatically.' Combined with 'proceed to fully and completely implement ... update prod binary to see it work', this is direct owner approval of the decision and its implementation and production trial."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0085
related_adrs:
  - ADR-0004
  - ADR-0051
  - ADR-0052
  - ADR-0055
  - ADR-0056
  - ADR-0064
  - ADR-0083
  - ADR-0084
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-15 (direction: improve periodic reconciliation with close-on-success; implement and deploy directly to production ahead of any release). The specific binding constraints (closure-state semantics, cadence, batch size) are the implementing agent's elaboration within that approved direction and are recorded for owner review. Implementation and production verification were in progress at acceptance; the production trial is the owner's stated gate before any release."
---

# ADR 0089 — Open reviews are re-evaluated against current ingestion code and close when the source ingests

## 1. Context and problem statement

A review case records *why* an input could not be ingested and which required fields
are missing, so an operator can resolve it. The queue is only meaningful while the
evidence and the ingestion code it was judged against are current.

On 2026-12-15 the production review queue held **2,946 open cases**, of which
**2,357 were a single missing `release_year`**. Measurement and code inspection show
these are a stale backlog, not a live defect:

- Every one was opened between 2026-12-08 and 2026-12-12, by a build whose release-year
  evidence chain was CUE → NFO → embedded tags only.
- [ADR-0085](0085-robust-release-year-discovery.md) (commit `a057d13`, 2026-12-14,
  shipped in 1.11.0 and now on production) broadened discovery to `[YYYY]` / `(YYYY)` /
  `-YYYY` / `_YYYY` directory shapes and up to two ancestor directories. A sample of five
  open cases (`complete/B/BE/Bedlam [18870]/[2006] Bring It On`,
  `complete/L/LY/Lynch Mob [8777]/[2017] …`, …) all carry a directory year the current
  parser accepts.
- **Nothing ever re-runs those sources.** The watcher enqueues only new or changed
  directories and explicitly skips a directory whose last job reached a terminal state
  with unchanged content (ADR-0055 continuation, `stable_handled_skip_map`). The admin
  review surface is list/detail/resolve/delete only — there is no re-trigger. And there is
  no "ingest succeeded → close the review" path: the only automatic closures are the
  reaper (source vanished) and variant auto-routing (ADR-0056).

[ADR-0085](0085-robust-release-year-discovery.md) §10 anticipated this and deferred the
stale rows to [ADR-0083](0083-stale-review-reaping.md), but ADR-0083 is explicitly scoped
to sources that *no longer exist* (its C05: "Reviews whose source path exists MUST NOT be
closed by this mechanism"). The now-parseable backlog therefore falls between the two
records: too present to reap, too old to be retried.

The consequence is structural, not incidental: **the review queue is write-only with
respect to ingestion improvements.** Every extractor improvement since December has
stranded its predecessors' failures, and an operator media edit (fixing a folder name,
adding an NFO) is not picked up until the next release ships. If no decision is made the
queue degrades permanently and operators stop trusting it.

The owner's direction for this record:

> "why not improve B so C isn't needed? Seems like that would be more robust and as the
> user edits media would be found and ingested on next run automatically."

> "I want you to implement the fix, then manually (or directly) update prod binary to see
> it work. I do not want to create a release until we see a significant decrease in the
> number of release_year missing flagged open reviews."

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| A year is required; never fabricate one | [ADR-0085](0085-robust-release-year-discovery.md), ADR-0079 admission policy | Re-evaluation reuses ingestion; it must not lower the bar |
| Reviews are resolvable by a human decision; keep the row as history | [ADR-0052](0052-membership-variant-conflict-review.md), [ADR-0083](0083-stale-review-reaping.md) | Close the case with a note; never delete |
| Automatic closures are attributable and never imply an operator decision | ADR-0056, ADR-0083 (`rejected` + note precedent) | Heal-close follows the same convention |
| Ingestion only ever reads the reserved inbound staging tree | [ADR-0004](0004-automatic-ingest.md), `resolve_inbound_root` | Re-evaluation reuses the same boundary; no new paths |
| Work must be bounded and fair, not a thundering herd | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Bounded batch per cycle |
| An unchanged handled directory is not re-enqueued forever | ADR-0051 quiescence, ADR-0055 skip map | Backoff for unchanged failures; change detection for edits |
| A directory that failed ingestion is left in place for the operator | [ADR-0084](0084-inbound-drop-resolution-outcomes.md), ADR-0064 | Re-evaluation must not delete or move a still-outstanding source |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Do nothing; operators resolve stale cases by hand | No code | 2,357 manual closures; every future extractor improvement re-strands a backlog | Rejected |
| **A — operator-driven re-evaluation**: an admin endpoint re-ingests a chosen review's source | No background churn; explicit | Backlog only clears when someone works it; edits wait for a manual trigger | Not recommended |
| **B — periodic reconciliation** (improved): a bounded job re-evaluates open reviews, closing them when the source ingests | Self-heals stale backlog, extractor improvements *and* operator edits on the next cycle; no release coupling | Re-evaluates open cases on a cadence; needs change detection + backoff to bound churn | **Selected** (owner direction) |
| **C — version-stamped one-shot**: stamp each review with its creating version; re-evaluate each stale review once per version bump | Bounded, predictable work per release | An operator edit waits until the *next release* to heal — strictly less responsive than B; the stamp is unnecessary once B has backoff + change detection | Rejected (owner: "improve B so C isn't needed") |
| Widen the watcher itself to retry open-review directories | Reuses the scan | Conflates the watcher's "new/changed content" contract with review hygiene; risks unbounded re-enqueue of unchanged failures | Rejected |

## 4. Decision

Two cooperating mechanisms, both confined to the API component:

### 4.1 Close-on-success primitive

When an ingestion for a source **succeeds** (a Track is committed for it), every **open**
review case whose `source_path` matches that source is closed automatically:

- `state = 'rejected'`, `resolved_at = now()`, and a resolution note naming the reason
  and the ingesting version (for example
  `re-evaluated successfully; release ingested by review reconciliation`).
- The row and its reason code are retained (never deleted), per ADR-0083.
- `resolved` is **not** used: it remains reserved for an explicit operator decision
  (ADR-0052/ADR-0056, and `resolved_distinct_decision` reads it as such). Automatic
  closure — including this one — is recorded as `rejected` with an explanatory note,
  consistent with ADR-0056 variant auto-routing and ADR-0083 reaping.

This primitive lives on the ingestion completion path, so **any** successful ingest —
watcher-driven, manual, or reconciliation-driven — heals the source's stale reviews. It
is keyed on `source_path`, not on the originating operation, so a review opened by an
older operation is closed by a newer successful ingest of the same directory.

### 4.2 Review reconciliation job

A bounded background job (a new durable schedule kind, seeded once per installation like
the auto-ingest watcher) periodically re-evaluates the open review queue:

1. It selects a bounded batch of open review cases (oldest first), skipping any case whose
   source path no longer exists (the reaper owns those) and any source that already has a
   queued or running ingest job (no double-enqueue).
2. For each selected case it resolves the case's source to a storage volume's inbound
   tree (the only place ingestion reads from) and computes the source's current content
   signature.
3. It re-enqueues an ordinary ingest job for the source — the same job the watcher would
   enqueue — so the **current** ingestion code (including ADR-0085 discovery) judges the
   source afresh. Re-enqueue is governed by:
   - **Change detection**: if the source's signature differs from the signature recorded
     at its last evaluation, it is re-evaluated immediately. This is how an operator media
     edit (renamed folder, added NFO, retagged file) is picked up "on the next run".
   - **Backoff**: an unchanged source that failed again is not retried every cycle; the
     wait grows with consecutive failures (for example 1h → 6h → 24h → daily) so a
     genuinely unfixable source does not churn. A signature change resets the backoff.
4. The per-source reconciliation state (last evaluated signature, last attempt time,
   consecutive-failure count) is durable, so the cadence survives restarts.

The job never ingests, moves, deletes or alters media itself: it only re-enqueues ingest
jobs and records reconciliation state. All ingestion effects — including the ADR-0064
consumption of a fully ingested directory — happen on the ordinary ingest path, under the
existing job limits, fencing and audit.

### 4.3 What is unchanged and out of scope

- The review lifecycle states (`open`/`resolved`/`rejected`) and the operator
  resolve/delete surface are unchanged.
- The reaper (ADR-0083), variant auto-routing (ADR-0056), junk deletion (ADR-0078) and
  the watcher's new/changed-content contract (ADR-0004/0051/0055) are unchanged; this
  record adds a mechanism beside them, it does not redefine them.
- The required-field admission bar is unchanged: re-evaluation reuses ingestion, so a
  source that is still genuinely incomplete opens (or keeps) a review. No year is ever
  fabricated.
- Out of scope: re-evaluating `resolved`/`rejected` cases, purging audit history, a new
  admin endpoint (option A), and any change to the review API contract.

## 5. Rationale

The defect was never the year parser — ADR-0085 fixed that — it was the absence of any
path that re-runs an outstanding source against the current code. Putting close-on-success
on the ingestion completion path means the queue heals from *any* successful ingest, and a
bounded reconciler supplies the missing re-runs. Splitting the two this way keeps the
healing logic in one place (the ingest path) and the scheduling logic in another (the
reconciler), neither of which has to know about the other's internals.

Owner direction chose improved-B over a version-stamped one-shot (C). The decisive reason
is responsiveness: under C an operator who fixes a folder name today waits for the next
release, while under B the next reconciliation cycle picks it up. C's only real advantage —
bounded work — is recovered in B by signature-change detection plus exponential backoff,
which bound churn on unchanged, unfixable sources without coupling healing to releases.

Recording automatic closure as `rejected` with a note, rather than `resolved`, preserves
the invariant that `resolved` means an operator accepted something (which
`resolved_distinct_decision` relies on) and matches the two existing automatic-closure
precedents. The note carries the true outcome, so the queue stays honest.

## 6. Binding architectural constraints and invariants

Binding (status `Accepted`).

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0089-C01 | A successful ingest MUST close every open review whose `source_path` matches the ingested source; the closed row MUST retain `state`, reason and history and MUST NOT be deleted. | V01 |
| ADR-0089-C02 | Automatic closure MUST set `state='rejected'` with a resolution note and MUST NOT set `state='resolved'`. | V01 |
| ADR-0089-C03 | Reconciliation MUST be bounded per cycle (a fixed maximum batch of open cases) and MUST audit each run's counts. | V02 |
| ADR-0089-C04 | A source whose content signature changed since its last evaluation MUST be re-evaluated on the next cycle regardless of backoff. | V03 |
| ADR-0089-C05 | An unchanged source that failed re-evaluation MUST NOT be retried on every cycle; the retry wait MUST grow with consecutive failures and reset on a signature change. | V03 |
| ADR-0089-C06 | Reconciliation MUST NOT enqueue a second ingest job for a source that already has a queued or running ingest job, and MUST NOT re-evaluate `resolved`/`rejected` cases or cases whose source path is gone. | V04 |
| ADR-0089-C07 | Reconciliation MUST NOT fabricate metadata, lower the admission bar, or ingest a source that is still incomplete; a still-incomplete source MUST keep an open review. | V05 |
| ADR-0089-C08 | Reconciliation MUST read and re-enqueue only within the reserved inbound staging tree of an active storage volume; it MUST NOT introduce a new filesystem boundary or touch media outside it. | V06 |
| ADR-0089-C09 | Re-evaluation MUST be idempotent: running it repeatedly against an unchanged, already-ingested source MUST NOT duplicate Tracks or reviews. | V07 |
| ADR-0089-C10 | Every reconciliation run that re-enqueues or closes anything MUST write one auditable summary (examined, re-enqueued, closed, skipped). | V02 |

## 7. Consequences and trade-offs

### Positive consequences

- The 2,357-case stale backlog drains without operator action, and every future extractor
  improvement heals its predecessors' failures automatically.
- An operator media edit is ingested on the next reconciliation cycle, not the next release.
- The queue converges on decisions a person can actually make; healing is attributable.

### Negative consequences and risks

- Re-evaluation re-enqueues ingest work for open cases, so a large queue causes sustained
  background ingestion. Mitigated by the bounded batch, the job limits, and backoff.
- A source that can never be completed (truly missing required metadata) is re-evaluated
  on a growing backoff indefinitely until an operator resolves or removes it. This is the
  honest outcome: the case stays visible, just not noisy.
- Close-on-success closes *all* open reviews for a source path. If an operator had
  deliberately left a different review open for the same directory, it is also closed —
  with a note. This is accepted: a successfully ingested source means no review for it
  should remain open.
- Reconciliation depends on resolving a review's source to a volume; a source that cannot
  be resolved to an active volume's inbound tree is skipped (and the reaper eventually
  handles a vanished source).

### Compatibility and product behavior

No API, schema or client contract change beyond a new durable schedule kind and internal
reconciliation state. Operator-visible: stale reviews close themselves with a note; the
queue shrinks to genuinely actionable items; edited media is ingested without a release.
Upgrade path: existing open reviews are simply picked up by the first reconciliation
cycles; rollback is to disable the schedule, which stops re-enqueue without touching data.

## 8. Security, privacy and data integrity

Reconciliation introduces no new trust boundary. It reads source signatures and re-enqueues
ingest jobs strictly inside the reserved inbound staging tree of active volumes
(`resolve_inbound_root`/`resolve_inbound_entry`), the same boundary ADR-0004 establishes;
absolute paths, traversal and symlinks are rejected by the existing resolver. It writes only
internal reconciliation state and review closure rows (retained, never deleted) and audit
summaries. No user input reaches the filesystem, no secrets are involved, and no media is
deleted or moved by reconciliation itself — ingestion effects remain on the fenced, audited
ingest path.

## 9. Performance, memory and operational implications

Each cycle examines a bounded batch of open cases; for each it performs a signature
computation (a bounded directory walk, already used by the watcher) and, when due, one
`enqueue_with_argument`. Re-enqueued ingest jobs run under the existing job limits and
fencing, so reconciliation cannot exceed the system's ingestion concurrency. The backlog
drains over successive cycles proportionally to the batch size; steady-state cost is one
signature check per still-open case per cycle, which backoff reduces for unchanged failures.
Operators can observe progress through the audit summaries and the shrinking open-review
count. Acceptance criterion for the production trial: a significant, observable decrease in
open `release_year`-missing reviews after the first reconciliation cycles, with no
unexpected ingest failures attributable to reconciliation.

## 10. Implementation, migration and recovery

- **Migration**: a durable per-source reconciliation state table (source path, last
  evaluated signature, last attempt time, consecutive-failure count), created idempotently
  and empty on upgrade.
- **Domain**: a new durable job/schedule kind for review reconciliation, seeded once per
  installation mirroring `ensure_volume_watchers`.
- **Store**: candidate selection (bounded, oldest-first, excluding vanished sources and
  sources with an open ingest job), reconciliation-state upsert/read, and the close-on-success
  store function keyed on `source_path`.
- **Handler**: the reconciliation handler (select → resolve volume → signature → backoff/
  change gate → re-enqueue → record state → audit), plus the close-on-success call wired into
  the ingest completion path.
- **Recovery**: closure is a retained state change; disabling the schedule stops re-enqueue.
  No irreversible operation is introduced.
- Sequencing: migration and store first, then the close-on-success primitive (independently
  testable), then the reconciler, then schedule seeding. Each lands with tests.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02 | database test: open review for a source; successful ingest of that source | review closed `rejected` with a note, row retained, `resolved` never set by automation | Planned |
| V02 | C03, C10 | database/handler test: batch larger than the cap; run audits counts | only the capped batch examined; one audit summary per run | Planned |
| V03 | C04, C05 | handler test: unchanged source fails twice (backoff grows); changed source re-evaluated immediately | change bypasses backoff; unchanged failure waits longer each time | Planned |
| V04 | C06 | handler test: source with a queued ingest job; resolved/rejected case; vanished source | none are re-enqueued/re-evaluated | Planned |
| V05 | C07 | ingest test: source still missing a required field is re-evaluated | review stays open; no Track committed; no field fabricated | Planned |
| V06 | C08 | code review + resolver tests: reconciliation resolves only inside active-volume inbound trees | traversal/absolute/symlink rejected; no path outside inbound | Planned |
| V07 | C09 | database test: re-run reconciliation against an already-ingested source | no duplicate Track or review | Planned |
| V08 | all | `make -C api test-database`, `make -C api test-ingest`, `make -C api prechecks`; production trial observation | suites pass; open `release_year` reviews decrease observably | Planned |

No check is marked Passed until executed. The production trial (owner-directed) is the
ultimate fitness check: deploy the binary directly, observe the open-review decrease, and
do not cut a release until the decrease is significant and the owner approves.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0085](0085-robust-release-year-discovery.md) | Supplies the re-evaluation path ADR-0085 §10 deferred, so its discovery actually heals the stale backlog |
| Related | [ADR-0083](0083-stale-review-reaping.md) | The reaper closes vanished-source reviews; this closes now-parseable ones. Together they converge the queue |
| Related | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Precedent for automatic review closure (`rejected` + note) and close-on-resolution |
| Related | [ADR-0052](0052-membership-variant-conflict-review.md) | Defines the review queue and the operator-decision meaning of `resolved` |
| Related | [ADR-0004](0004-automatic-ingest.md) | The inbound staging boundary reconciliation re-enqueues within |
| Related | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | Quiescence discipline the change detection mirrors |
| Related | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Bounded, fair work discipline reused by the reconciler batch |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | A successful re-ingest consumes the directory through this existing path |
| Related | [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | The drop-resolution model; reconciliation only re-runs ingestion for outstanding sources |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-15 | Proposed | Session (agent-authored) | Written from the stale-queue measurement and the owner's direction |
| 2026-12-15 | Accepted | Project owner | "why not improve B so C isn't needed? … as the user edits media would be found and ingested on next run automatically." Plus: "yes draft ADR and then proceed to fully and completely implement … update prod binary to see it work. I do not want to create a release until we see a significant decrease in the number of release_year missing flagged open reviews." |

The owner selected the architectural direction (improved-B periodic reconciliation with
close-on-success, deployed directly to production ahead of any release) and authorized its
implementation and production trial. Per the repository ADR policy, a direct owner
instruction selecting the architectural direction is sufficient approval for that precise
decision, so this record is created `Accepted` with the instruction recorded above as its
provenance. The agent did not accept the decision on the owner's behalf; the acceptance
below is the owner's own instruction. The specific binding constraints (closure-state
semantics, cadence, batch size) are the implementing agent's elaboration within that
approved direction and are recorded in §14 for owner review.

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Elaborations recorded for owner review (the owner approved the direction and delegated
implementation; these are the implementing agent's choices within it, surfaced so the owner
can redirect if desired):

1. **Closure state semantics.** Automatic closure uses `rejected` + note (consistent with
   ADR-0056/0083), reserving `resolved` for operator decisions. If the owner prefers
   successful re-ingestion to read as `resolved`, that is a small change but breaks the
   "resolved = operator decision" invariant.
2. **Cadence and batch size.** The reconciliation interval and batch size are implementation
   defaults (chosen to drain the 2,357-case backlog within a reasonable window under the
   production trial). The owner may want a specific cadence.
3. **Production trial mechanism.** The owner directed deploying the binary directly to
   production to observe the decrease before any release. The exact mechanism
   (rebuild-and-replace the running image vs. a disposable verification first) will be
   confirmed before touching production.