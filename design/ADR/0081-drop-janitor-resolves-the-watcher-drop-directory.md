---
id: ADR-0081
title: "Drop janitor resolves the drop directory from the volume's watcher"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - background-processing
summary: "The drop janitor follows the volume's auto-ingest watcher drop directory instead of a hardcoded default, defaults an omitted payload value to that drop, and reconciles an already-seeded schedule pinned to a missing directory once with an audited ingest.janitor.repoint row while never overwriting a configured directory that exists."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner MEL-27 task instruction in the 2026-12-13 session, which states the required behaviour: the janitor MUST resolve the drop directory the same way the watcher for that volume does; make dropDirectory optional and default it to the volume's watcher drop; seed it from the watcher at install; when an existing janitor schedule's drop does not exist but the watcher's does, reconcile it once with an ingest.janitor.repoint audit row, never silently and never overwriting an operator-intentional value that exists."
status_authority: "Project owner"
status_reference: "Same owner instruction as decision_reference; the instruction selects this precise behaviour and is the approval for this record."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0004
  - ADR-0047
  - ADR-0055
  - ADR-0067
legacy_ids: []
qualification: "Accepted by owner instruction 2026-12-13. Implementation and automated verification passed 2026-12-13 on synthetic resources; the production dry-run required before enforce-mode enablement remains outstanding because this environment has no authenticated production session."
---

# ADR 0081 — Drop janitor resolves the drop directory from the volume's watcher

## 1. Context and problem statement

[ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) §4.2 adds a
periodic `drop_janitor` job seeded once per active storage volume "like
`auto_ingest`", scanning "the resolved inbound drop tree". The implementation
seeded the janitor payload with the hardcoded
`DEFAULT_DROP_DIRECTORY` (`incoming`) at
`api/src/store/auto_ingest.rs::ensure_volume_janitors`, while a volume's
auto-ingest watcher may be configured with a different `dropDirectory`.

The production installation revealed the consequence: its watcher scans
`complete`, but every janitor cycle audited
`dropDirectory=incoming skipped=drop-missing` — five runs, five skips, zero
directories ever classified. The feature was inert: no receipt, reclaim,
invalidation or report-only classification ever ran against the real drop.
An existing schedule also keeps its old payload across upgrades, so correcting
only the seeding path would leave deployed installations broken.

Affected boundary: the scheduler control plane inside the API (schedule
payloads, the watcher and the janitor). Storage, the consumption mechanism, the
OpenAPI contract and the safety constraints of ADR-0067 are unchanged.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The janitor scans the same inbound drop as the watcher for that volume | Owner MEL-27 task instruction, 2026-12-13; [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) §4.2 | The watcher payload is the source of truth |
| The janitor payload's `dropDirectory` is optional and defaults to the watcher drop | Owner MEL-27 task instruction | CLI one-off runs and older schedules resolve the same directory |
| An existing schedule pinned to a missing drop is reconciled once, audited, never silently | Owner MEL-27 task instruction | A deployed installation heals without a manual SQL edit |
| A configured drop that exists is never overwritten | Owner MEL-27 task instruction | Operator intent wins over automatic reconciliation |
| No new service, job kind, endpoint, contract or deletion path | Root `AGENTS.md`; [ADR-0004](0004-automatic-ingest.md) C02; [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) C06/C11 | Fix stays inside the existing schedule and handler |
| Report-only remains the default; enforce stays owner-gated | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) C12 | The fix must not enable deletion |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the hardcoded `incoming` seed | No code change | The janitor stays inert on any installation whose watcher uses another drop; the owner's production drop is never cleaned | Rejected |
| Follow the watcher dynamically and ignore any janitor payload value | One source of truth; always correct | Removes the operator's ability to run or pin the janitor on a different directory (for example a one-off audit of a second drop) | Rejected as the only rule; retained as the default |
| Repoint whenever the janitor and watcher differ | Self-healing | Silently overwrites a deliberate operator configuration; updates on every cycle | Rejected |
| Fail the janitor schedule with a permanent error when the drop is missing | Visible failure | No self-healing for deployed schedules, no durable audit of the correction, and a missing drop that is about to be created becomes a false failure | Rejected |
| Seed from the watcher, keep an explicit value authoritative, and repoint a missing value once with an audit | Matches the watcher, preserves operator intent, heals deployments, auditable | Adds one bounded query and one update path to the seeder/handler | **Selected** |

## 4. Decision

Accepted by the project owner on 2026-12-13 (section 13).

1. **Seeding.** `ensure_volume_janitors` resolves the drop directory from the
   active `auto_ingest` schedule for the same volume and writes that value into
   the new `drop_janitor` payload. A volume with no watcher keeps
   `incoming` (the watcher default).
2. **Defaulting.** A `drop_janitor` payload without `dropDirectory` resolves, at
   run time, to the volume's watcher drop, then to `incoming` when no watcher
   exists. The CLI's `--drop-directory` is optional and omits the field when not
   supplied.
3. **Reconciliation.** When a seeded janitor schedule's configured drop does not
   exist and the watcher's drop does exist, the handler repoints the schedule
   payload once, writes an `ingest.janitor.repoint` operations-audit row naming
   the schedule and both directories, and runs the current cycle against the
   watcher drop. The update is conditional on the payload still holding the old
   value, so a repeated or stale message cannot repoint or re-audit.
4. **Preservation.** A configured drop that exists is never overwritten, even
   when the watcher names a different directory.

Out of scope: changing the janitor's classification, deletion authorization,
per-cycle bounds, receipt format, OpenAPI contract or admin-control surface; and
deleting anything outside the resolved inbound root (ADR-0067 C06).

## 5. Rationale

The watcher already owns the per-volume drop configuration; duplicating it as a
hardcoded constant was an implementation defect, not a second design. Resolving
the value from the watcher makes the two jobs agree by construction and keeps
the existing control plane: the same schedule payloads and endpoints remain
authoritative.

Reconciliation only when the pinned value is *missing* is the narrow rule that
distinguishes a stale seed from deliberate intent. The update is conditional and
audited, so it is not silent, and an operator who moves the drop deliberately
keeps control simply by keeping the configured directory present.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0081-C01 | A newly seeded `drop_janitor` schedule MUST name the `dropDirectory` the volume's active `auto_ingest` watcher names; when the volume has no watcher it MUST use `incoming`. | V01 |
| ADR-0081-C02 | A `drop_janitor` payload that omits `dropDirectory` MUST resolve to the volume's watcher drop at run time, and `melodee admin drop-janitor` MUST omit the field unless `--drop-directory` is supplied. | V03 |
| ADR-0081-C03 | When a seeded janitor schedule's configured drop does not exist and the watcher's drop does, the handler MUST repoint the schedule exactly once, MUST write an `ingest.janitor.repoint` audit row naming the schedule and both directories, and MUST scan the watcher drop for that cycle. | V02 |
| ADR-0081-C04 | The janitor MUST NOT overwrite a configured drop directory that exists, and MUST NOT repoint or audit when the payload already names the watcher drop. | V02/V03 |
| ADR-0081-C05 | The change MUST NOT add a job kind, endpoint, OpenAPI change, deletion path or enforce-mode enablement; report-only remains the default. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- The janitor actually classifies the volume's drop instead of skipping every
  cycle, so receipts, reclaim candidates, invalidations and the dry-run report
  become meaningful on installations whose watcher uses `complete` or another
  directory.
- Existing deployments heal on the next cycle without a manual database edit,
  and the correction is visible in the operations audit.

### Negative consequences and risks

- The seeder and handler now read the watcher payload, adding one small query per
  seeding pass and one per janitor run. Bounded and negligible.
- A repoint writes to an operator-visible schedule payload. Mitigated by the
  missing-drop precondition, the exact-one audit row and the preservation rule.
- If a watcher is retired while the janitor remains, the janitor falls back to
  `incoming`; that is the pre-existing control-plane behavior and is unchanged
  by this record.

### Compatibility and product behavior

No OpenAPI, schema, migration or wire change. Behavior changes only for the
janitor's scan target, which was previously inert. Report-only remains the
default and enforce remains gated on owner review (ADR-0067 §4.5).

## 8. Security, privacy and data integrity

No new trust boundary or credential. The drop path still resolves through the
single inbound-root resolution with symlink refusal and traversal rejection
(ADR-0047, ADR-0067 C06). Repointing reads a schedule payload already visible to
the operations surface and writes only the `dropDirectory` field, conditionally
and audited. No deletion authority is added or widened.

## 9. Performance, memory and operational implications

One bounded schedule-payload query per active volume at seeding and one per
janitor run. No media read, no per-directory cost. The janitor's own per-cycle
budget, single-instance control and audit counters are unchanged. Operators gain
one audit action to monitor: `ingest.janitor.repoint`.

## 10. Implementation, migration and recovery

Implementation is confined to `api/src/store/auto_ingest.rs` (watcher-drop
resolution, seeding and the conditional repoint update) and the
`DropJanitorHandler` in `api/src/job_handlers.rs` (default resolution and
reconciliation), plus the CLI's optional flag. No migration is required: the
reconciliation updates an existing `job_schedule.payload_json` value.

Rollback is safe: reverting only stops future repoints; an already-repointed
schedule is an ordinary valid payload. A failed repoint leaves the schedule and
the filesystem untouched and is retried on the next cycle.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0081-C01 | `auto_ingest::drop_janitors_are_seeded_with_the_watcher_drop_directory` | A watcher on `complete` seeds the janitor with `complete`; a watcher on the default seeds `incoming` | Passed 2026-12-13 |
| V02 | ADR-0081-C03/C04 | `drop_janitor::janitor_scans_the_watcher_drop_and_repoints_a_missing_drop_once` | The missing `incoming` drop is repointed to `complete`, audited exactly once, and the watcher drop is scanned; a later run does not re-audit | Passed 2026-12-13 |
| V03 | ADR-0081-C02/C04 | `drop_janitor::janitor_keeps_an_existing_configured_drop`; `drop_janitor::janitor_defaults_to_the_watcher_drop_when_the_payload_omits_it`; `c6_mock::drop_janitor_sends_an_explicit_drop_directory_when_requested` | An existing drop is preserved; an omitted payload value follows the watcher; the CLI omits the field by default and sends an explicit override | Passed 2026-12-13 |
| V04 | ADR-0081-C05 | `make contracts-check`; the existing ADR-0067 janitor and enforce suites | No contract drift; no new deletion or enforce behavior | Passed 2026-12-13 |

Production dry-run: blocked in the implementation environment because no
authenticated production session exists (the CLI profile points at
`https://music.shildreth.com` but holds no credential, and a report-only run
still needs an authorized session). The owner must run the ADR-0067 §4.5 dry-run
after this change is deployed or supplied with an authorized session; enforce
mode remains disabled.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | The drop janitor, its safety model, report-only rollout and enforce gating; this record corrects its drop resolution without changing the decision |
| Related | [ADR-0004](0004-automatic-ingest.md) | The auto-ingest watcher whose payload is the per-volume drop configuration, and the no-contract-change control plane |
| Related | [ADR-0047](0047-inbound-sibling-of-volume.md) | The single inbound-root resolution and containment rules |
| Related | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | The bounded, fairly truncated scan behavior the janitor reuses |
| Requirement | Owner MEL-27 task instruction, 2026-12-13 | The required drop-resolution and reconciliation behavior |

## 13. Decision authority and lifecycle history

This record was authored as `Accepted` because the project owner's MEL-27 task
instruction selected the precise behavior: the janitor must resolve the watcher's
drop, the payload field must be optional with that default, seeding must use the
watcher value, and a missing existing value may be repointed once with an audit
row while an existing value is preserved. No architectural authority beyond that
instruction is claimed.

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Coding agent on owner instruction | Authored to record the owner-selected drop-resolution behaviour for MEL-27. |
| 2026-12-13 | Accepted | Project owner | Owner MEL-27 task instruction (2026-12-13) specifying the required behaviour, including the audited one-time repoint and the preservation rule. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records an owner-selected behavior
change implemented in the same change. Outstanding: the production dry-run and
the owner's enforce-mode decision (ADR-0067 §4.5) remain after deployment. The
Admin UI drop-health view remains a follow-up consumer surface and is not part of
this record.
