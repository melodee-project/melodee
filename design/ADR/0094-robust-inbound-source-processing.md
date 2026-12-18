---
id: ADR-0094
title: "Robust inbound source processing, reconciliation, operator controls and modular inbound metadata"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - ingestion
  - background-processing
  - metadata
  - automation
  - api
  - ui-architecture
summary: "Watcher state is revisioned, reconciliation updates watcher consumption state, operators can retry or ignore stuck inbound paths, metadata parsing is decomposed into focused components, review cases are deduplicated, ignored/residual content is reported, and metadata conflicts are normalized without fabricating values."
date_recorded: "2026-12-18"
date_proposed: "2026-12-18"
date_accepted: "2026-12-18"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-18 session: 'proceed to fully and completely implement all 12 suggestions' following the assistant's concrete list of 12 robustness suggestions, and 'Take caution not to make master god type classes with all the parsing and discovery workflows - perhaps look at breaking each into a separate class that is called by a manager type class.'"
status_authority: "Project owner"
status_reference: "Same owner instruction in the 2026-12-18 session selecting the complete 12-item proposal and the manager/components decomposition."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0004
  - ADR-0051
  - ADR-0055
  - ADR-0064
  - ADR-0084
  - ADR-0089
  - ADR-0090
related_adrs:
  - ADR-0016
  - ADR-0018
  - ADR-0052
  - ADR-0067
  - ADR-0079
  - ADR-0085
  - ADR-0091
  - ADR-0093
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-18 as a direct instruction to implement the 12-item proposal. Implementation and verification are recorded in sections 10 and 11; no production deployment, release tag or publication is authorized by this record alone."
---

# ADR 0094 — Robust inbound source processing, reconciliation, operator controls and modular inbound metadata

## 1. Context and problem statement

Production diagnosis of `/incoming/complete` showed releases retained for three
different reasons: terminal `source.incomplete` failures skipped at emission by
the ADR-0055 continuation, `review_required` runs retained because open reviews
kept committed tracks below the source audio count, and non-candidate residue or
unsupported content. The existing watcher the reconciliation job (ADR-0089) did
not update `auto_ingest_album_state` or trigger consumption, so even a successful
re-evaluation could leave a fully ingested directory in the drop. Stable-handled
state had no policy revision, retry or ignore path. Metadata parsing also missed
common release directory/filename shapes, confusable artist/title variants and
legacy sidecar encodings. The owner selected all 12 recommended changes and
explicitly required focused parser/discovery components coordinated by a manager
rather than one monolithic class.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Fully ingested sources leave the drop after reconciliation or operator action | ADR-0004 C04, ADR-0089 | Reconciliation success must update watcher state/consumption |
| Never fabricate required metadata or track boundaries | ADR-0013, ADR-0079, ADR-0090 C01 | Normalization may equate harmless differences; genuinely conflicting/missing values still review |
| Bounded, fair scans and unchanged failures not re-enqueued forever | ADR-0051, ADR-0055, ADR-0089 | Revision key, explicit retry/ignore and existing backoff bound churn |
| Never blanket-delete the drop or violate the inbound boundary | ADR-0004 C03/C06, ADR-0047, ADR-0064, ADR-0091 | Operator actions validate inbound paths; ignore leaves media in place |
| Review cases retain history and remain one current open case | ADR-0083, ADR-0089 | Duplicate open rows are closed with notes, never deleted |
| Contract changes are additive MINOR under `/api/v1` | ADR-0016 | New inbound action operation and optional diagnostics fields only |
| Admin UI is API-only and capability-gated | ADR-0032, ADR-0033, ADR-0093 | Actions require existing storage/admin capabilities and never touch the filesystem directly |
| Audiobook/spoken-word policy is explicit | ADR-0079, ADR-0084 | Excluded/audiobook sources are classified and reported, not retried as generic missing metadata |
| Avoid god classes | Owner instruction 2026-12-18 | Separate parser, scanner, consumer, state-policy, residue-reporter and action components under manager entry points |
| Existing clients remain compatible | ADR-0016 | Responses only gain optional fields; new operation is additive |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Patch each production failure manually | Minimal code | Repeats for every release; leaves reconciliation/consumption state broken | Rejected |
| Retry every unchanged failed directory every scan | Simple | Unbounded churn; defeats ADR-0055/ADR-0089 backoff | Rejected |
| Add a single large inbound handler with all parsing, scanning and actions | Fewer files | Hard to test and review; owner explicitly rejected god classes | Rejected |
| Revisioned watcher state + reconciliation state updates + operator retry/ignore + focused parser/manager components + additive diagnostics/action API | Fixes the state gaps, keeps bounded churn, gives operators control, and keeps responsibilities testable | Requires migration, additive contract/UI change and regeneration | **Selected** |

## 4. Decision

1. **Revisioned watcher state and reconciliation completion.** `auto_ingest_album_state` stores the source policy revision that accepted a directory. States from an older revision are not treated as stable-handled. Successful ingest (including ADR-0089 reconciliation and manual retries) updates the directory's watcher state to the new job/signature so the next scan consumes a fully committed directory.
2. **Operator retry/ignore.** A capability-gated additive API operation lets an operator retry a stuck inbound path (enqueues ordinary ingest and updates watcher state) or ignore/quarantine it (durable flag; no media deletion), and unignore/retry. Review resolution also resets reconciliation/source state so the source is re-evaluated.
3. **Modular parsing and discovery.** Directory-name, filename, sidecar decoding, CUE parsing and metadata-equivalence components live in `api/src/ingest/metadata/` and are called by the source discovery manager in `source.rs`. Scan, consume, state-policy, residue reporting and operator action components live in `api/src/ingest/inbound/` and are coordinated by `InboundDropManager` / `AutoIngestHandler`.
4. **Metadata robustness.** Directory parsing handles `Artist (YYYY) Title` and related shapes; filename parsing handles `CDn_m`, `D-nn`, `PartNN` and multi-disc forms; sidecar decoding detects common legacy single-byte encodings; CUE parsing salvages valid track numbers/dates when a metadata line is malformed while still refusing invented boundaries; artist comparison equates `Last, First` and `First Last`; title comparison ignores release-type suffix markers such as `CDS`/`CD`/`EP`/`Single`/`LP`.
5. **Editable review path for genuinely incomplete metadata.** Review resolution remains the operator decision point; missing-field review detail exposes candidate metadata and a retry/re-evaluate action. No required value is fabricated by ingestion.
6. **Review deduplication.** `record_review` reuses an existing open case for the same source path/subject/reason, and a partial unique index enforces one current open case; migration closes existing duplicates as `rejected` with a supersession note.
7. **Explicit audiobook/video/residual classification and reporting.** `.m4b` and detected spoken-word/audiobook sources are classified with stable reasons rather than generic `source.incomplete` loops; root-level ignored files (including unsupported extensions) and artwork-only residue directories are reported in scan audit and inbound diagnostics; the existing janitor/drop policy remains the deletion authority (no new blanket deletion).
8. **Diagnostics and alerts.** Inbound diagnostics expose stable-handled/ignored/excluded classification, ignored root/residue counts and failure reasons, plus actions from the Admin UI; the scan audit records ignored counts. No new service or runtime component is introduced.

What is unchanged: required-field admission, exact audio-count consumption gate, inbound-only filesystem boundary, no blanket deletions, existing review states and deletion cascade, existing schedule control plane and janitor enforce gating.

## 5. Rationale

The production failures were state-machine and boundary problems more than parser bugs. Making reconciliation update the state that consumption reads closes the stranded-folder loop; revisioning the stable-handled skip makes future parser improvements take effect; explicit retry/ignore gives operators a bounded escape hatch; and decomposing parsing/discovery keeps each behavior independently testable. Normalizing only provably equivalent metadata differences preserves the no-fabrication invariant while removing false conflicts.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0094-C01 | A successful ingest for a source path MUST update matching watcher state (job/signature/revision) so the watcher can consume a fully committed directory; reconciliation MUST NOT leave a fully ingested directory stranded. | V01 |
| ADR-0094-C02 | Stable-handled/terminal-failure state from an older source revision MUST NOT be skipped as stable; operator retry MUST enqueue ordinary ingest and update state; operator ignore MUST skip emission without deleting media. | V02 |
| ADR-0094-C03 | Directory/filename/CUE/sidecar/equivalence behavior MUST live in focused metadata components called by the source manager; scan/consume/state/report/action behavior MUST live in focused inbound components called by an inbound manager. | V03 |
| ADR-0094-C04 | Metadata normalization MUST equate harmless artist/title variants while genuinely missing or conflicting required fields still fail/review; no required value or CUE boundary is fabricated. | V04 |
| ADR-0094-C05 | One open review per `(source_path, subject, reason_code)` MUST be enforced; duplicates closed by migration/record reuse MUST remain as history, never deleted. | V05 |
| ADR-0094-C06 | Audiobook/spoken-word/excluded sources and ignored root/residue entries MUST be reported with stable reasons; `.m4b` MUST NOT become release audio; existing janitor/enforce and no-blanket-delete constraints remain. | V06 |
| ADR-0094-C07 | New API operations/fields MUST be additive under `/api/v1`, capability-gated, inbound-path validated, audited and never return host paths or bypass storage boundaries. | V07 |
| ADR-0094-C08 | Review resolution MUST reset reconciliation/source state so the resolved source is re-evaluated without requiring a manual re-drop. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Stuck folders have an explicit, inspectable reason and operator action.
- Future parser/extractor changes automatically retry old failures once.
- Common scene metadata conflicts normalize instead of failing.
- Reconciliation and manual/reviewed ingestion actually drain completed folders.

### Negative consequences and risks

- One schema migration and additive contract/UI changes; duplicate open review cleanup is irreversible history state only in the sense that closure is recorded (rows retained).
- Revision bump re-evaluates existing terminal failures once; bounded by the watcher and backoff.
- Legacy sidecar decoding heuristic can misdecode unknown encodings; it is deterministic and bounded.

### Compatibility and product behavior

Additive `/api/v1` operation and optional response fields under ADR-0016; existing operations unchanged. No release, publication or production deployment authorized.

## 8. Security, privacy and data integrity

Actions require `admin_storage` and `admin_catalog`, validate paths through the existing inbound-root/symlink-refusing resolver, and never accept absolute host paths from clients. Ignore stores no media content and deletes nothing. Review deduplication retains history rows. No secrets or host paths are returned.

## 9. Performance, memory and operational implications

Scan budgets unchanged. Metadata parsing remains within existing bounded file/depth/sidecar limits. Diagnostics use bounded queries and existing path-scoped endpoints. Review dedupe adds one partial index.

## 10. Implementation, migration and recovery

- Migration `0107_inbound_robustness.sql` adds watcher state revision/ignore columns and unique open-review identity; migration runner embeds it.
- New modules `api/src/ingest/metadata/` and `api/src/ingest/inbound/`.
- API/UI additive actions and diagnostics; OpenAPI and consumers regenerated.
- Recovery: retry/ignore can be cleared; migration is forward-only; existing state rows default revision 0 and re-arm once.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | Store test `album_state_ignore_revision_refresh_and_rearm_round_trip` plus source/ingest code review | refreshed state points at new job/signature and clears ignore; watcher consumption reads refreshed state | Passed |
| V02 | C02 | `ingest::inbound::state` tests and API `inbound_operator_actions_retry_ignore_metadata_and_are_capability_gated` | stale revision/ignored excluded; retry/ignore/unignore behavior verified | Passed |
| V03 | C03 | Module review plus `cargo test --lib` (302 tests), clippy and contract checks | focused metadata/inbound components called by managers; no monolithic parser | Passed |
| V04 | C04 | Module tests for directory/filename/equivalence/sidecar/CUE plus `operator_metadata_override_wins_over_conflicting_cue_and_tags` | new shapes/encodings normalize; genuine conflicts/missing still review; override is explicit | Passed |
| V05 | C05 | `duplicate_open_reviews_reuse_the_current_case` + migration 0107 | one open case per source/subject/reason; duplicates retained as rejected history | Passed |
| V06 | C06 | `classify` tests + `scan_reports_ignored_excluded_root_and_residue_categories` | `.m4b` excluded, audiobook dirs/ignored root/residue reported without blanket deletion | Passed |
| V07 | C07 | `inbound_operator_actions_retry_ignore_metadata_and_are_capability_gated`, `contract_api`, contract/version/ADR checks | additive operation/fields, capability gating, traversal rejection and audit verified | Passed |
| V08 | C08 | `rearm_review_source` + store rearm test and review-resolve handler path review | resolved/rejected review resets scan/reconciliation state and retries when resolvable | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0004](0004-automatic-ingest.md) | Adds state revision, actions and reconciliation completion without changing ingest authority |
| Refines | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | Preserves quiescence; stale-revision state restarts observation |
| Refines | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Stable-handled skip is revisioned and operator-bypassable |
| Refines | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Consumption now follows refreshed reconciliation state |
| Refines | [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | Adds explicit classification/reporting and ignore action without blanket deletion |
| Refines | [ADR-0089](0089-review-reconciliation.md) | Reconciliation updates watcher state and review resolution re-arms sources |
| Refines | [ADR-0090](0090-ingestion-owned-cue-splitting-and-sidecar-metadata.md) | Expands bounded local metadata parsing and equivalence |
| Related | [ADR-0093](0093-inbound-review-and-ingest-diagnostics.md) | Extends diagnostics with actions/reasons |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-18 | Proposed | Coding agent | Written from the owner's instruction to implement all 12 suggestions |
| 2026-12-18 | Accepted | Project owner | Owner instruction: "proceed to fully and completely implement all 12 suggestions" and the explicit manager/components constraint |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Implementation, tests, contract regeneration and
changelogs are completed in the same change. No production deployment or release
is authorized by this record.
