---
id: ADR-0062
title: "Extended release edition folding and creation-time studio-title normalization"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - catalog
  - identity
  - ingestion
summary: "Extends the accepted release canonical key to bracketed and dash-separated edition suffixes, and lets a creation-time fold and studio-title normalization handle decorated reissues under explicit owner-approved year rules."
date_recorded: "2026-12-09"
date_proposed: "2026-12-09"
date_accepted: "2026-12-09"
date_rejected: null
date_superseded: null
decision_authority: "owner (Steven)"
decision_reference: "Owner acceptance in the 2026-12-09 project conversation: 'proposals are accepted. proceed.'"
status_authority: "owner (Steven)"
status_reference: "Owner acceptance in the 2026-12-09 project conversation: 'proposals are accepted. proceed.'"
supersedes: []
superseded_by: []
amends:
  - ADR-0058
amended_by: []
refines: []
related_adrs:
  - ADR-0056
  - ADR-0058
legacy_ids: []
qualification: "Accepted by the owner 2026-12-09. Implemented and verified by the API prechecks on 2026-12-09: migration 0096, bracketed/dash key, guarded reissue-year fold (D2b) and creation-time studio-title normalization (D3). A populated production-size migration rehearsal remains open."
---

# ADR 0062 — Extended release edition folding and creation-time studio-title normalization

## 1. Context and problem statement

ADR-0058 established edition-suffix folding for release identity. Three gaps
remain in the implemented form (`api/migrations/0092_release_edition_folding.sql`,
`api/src/store/catalog.rs::resolve_or_create_release`):

1. `melodee_canonical_release_key` strips only parenthesized `(...)` suffixes.
   Bracketed forms (`[Deluxe Edition]`), dash-separated forms
   (`- 2013 Remaster`) and similar decoration survive, so duplicates for those
   forms are still created at ingest.
2. Creation-time fold requires the incoming `original_year` to equal the existing
   release's year. A decorated reissue tagged with its reissue year (for example
   `"The Stranger (30th Anniversary Edition)"`, `2008`) therefore fails the guard
   against the canonical `"The Stranger"`, `1977`, and a duplicate release is
   created even though the canonical key matches.
3. If the decorated edition is ingested first, the Release keeps the decorated
   display title until a manual ops normalization runs. The surviving catalog
   title is therefore ingest-order dependent.

ADR-0058's owner-approved direction is that the original studio title survives and
that a re-issue contributes only better audio and additional tracks. Extending
the derivation and creation behavior is an amendment of ADR-0058 and requires an
explicit owner decision because it changes when two releases are considered the
same identity.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Original studio title survives; re-issues contribute audio and extra tracks | Owner direction 2026-12-10, recorded in [ADR-0058](0058-release-edition-folding.md) section 4 | Extend folding and normalize the display title at creation |
| Never fold different performances or genuinely different releases | [ADR-0058](0058-release-edition-folding.md) C01 | Protect performance markers across every delimiter form |
| Never fold two clean studio titles with different years | [ADR-0058](0058-release-edition-folding.md) C01 | Constrain the reissue-year relaxation |
| Every fold and normalization is audited and respects editorial locks | [ADR-0058](0058-release-edition-folding.md) C03, C06 | Audit creation-time effects too |
| No `/api/v1` wire change | [ADR-0016](0016-ecosystem-versioning.md); [ADR-0058](0058-release-edition-folding.md) C04 | Internal identity and display behavior only |
| Two clean same-name releases from different decades remain distinct | Self-titled album risk identified in review | Explicit non-folding guard required |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep ADR-0058 exactly as implemented | No new decision | Bracketed/dash editions and reissue-year-tagged deluxe drops keep creating duplicate releases; ingest-order-dependent titles persist | Rejected |
| Extend the canonical key to `(...)`, `[...]` and ` - <edition>`, normalize the display title at creation, and apply a guarded reissue-year rule (recommended) | Closes all three observed gaps; keeps one derivation; preserves performance markers; title becomes ingest-order independent | Requires owner decisions on vocabulary, year relaxation and audit behavior; migration on a populated database must be tested | Recommended |
| Keep the strict year guard and rely only on the operator-invoked reissue fold script | No year-relaxation risk | Duplicates persist between ingest and the next operator pass; unattended drops still accrue duplicates | Not recommended as the sole mechanism |
| Fold on title alone across all years | Maximum deduplication | Would merge self-titled albums from different decades and distinct releases; catastrophic false merges | Rejected |

## 4. Decision

Accepted by the owner on 2026-12-09. Implementation applies the guarded
reissue-year relaxation (D2(b)) and creation-time title normalization (D3)
described below.

1. **Sub-decision D1 (vocabulary).** Extend `melodee_canonical_release_key` to
   strip trailing `[...]` and ` - <edition/remaster>` decoration in addition to
   the accepted `(...)` forms, keeping the performance markers (`live`,
   `acoustic`, `unplugged`, `concert`, `tour`, `soundtrack`, `ost`) protected
   across **all** delimiter forms.
2. **Sub-decision D2 (reissue-year guard).** Choose either:
   - **(a) strict guard:** keep `original_year = incoming_year` for creation-time
     folds and rely on the operator-invoked reissue fold; or
   - **(b) guarded relaxation:** allow a creation-time fold across years **only**
     when the incoming title carries an explicit edition/reissue/remaster suffix
     **and** `incoming_year > existing.original_year`. Two clean studio titles
     with different years MUST never fold.
3. **Sub-decision D3 (creation-time title normalization).** When creating a
   brand-new Release whose observed title carries a strippable edition suffix,
   store the clean studio display title immediately, recording the raw observed
   title in audit/provenance, and respect an active editorial `title` or
   `original_year` lock.

Out of scope: retroactive catalog rewrites beyond the existing operator fold and
normalization scripts, changes to the ADR-0056 routing table, and any wire
contract change.

## 5. Rationale

The observed defects are all consequences of the derivation's delimiter coverage
and of comparing a decorated reissue against an undecorated original under a
strict year equality. Extending the same generated-key model keeps one source of
truth and lets the database index the identity. The guarded year relaxation
captures the common `original year` versus `reissue year` case without allowing
the dangerous clean-title cross-decade merge. Normalizing the display title at
creation makes the surviving catalog independent of ingest order and matches the
owner's studio-title direction.

## 6. Binding architectural constraints and invariants

These constraints are proposed and do not bind until the owner accepts this
record.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0062-C01 | Performance markers MUST remain protected from stripping across all delimiter forms (`(...)`, `[...]`, `- ...`). | V01 |
| ADR-0062-C02 | Two undecorated releases with different `original_year` MUST NEVER fold automatically. | V02 |
| ADR-0062-C03 | Every creation-time fold and title normalization MUST be audited in `operations_audit` and MUST respect editorial `title` and `original_year` locks. | V03 |
| ADR-0062-C04 | No `/api/v1` wire schema change. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Bracketed and dash-separated editions fold instead of duplicating.
- Decorated reissues can fold at creation under an explicit, narrow rule.
- The surviving display title no longer depends on which edition was ingested
  first.

### Negative consequences and risks

- A wider key vocabulary increases the surface that must be tested; the
  protected-marker list must be complete.
- The year relaxation (if D2(b) is chosen) can fold a genuinely distinct
  later-year release when its title looks decorated; the audit and the
  decorated-title requirement bound the risk but do not eliminate it.
- Changing a generated-column function may require dropping and re-adding the
  generated column on a populated database; this must be rehearsed.
- Retroactive normalization of already-created rows is not automatic.

### Compatibility and product behavior

No `/api/v1` change. Catalog identity and display titles improve; existing
release rows are not rewritten by the migration unless the operator fold runs.
Editorial locks are respected, so an explicitly curated title is never silently
changed.

## 8. Security, privacy and data integrity

The derivation is deterministic from stored text. Creation-time normalization
writes only display metadata and an audit row; it never deletes a release, track
or audio object. Editorial locks are an authorization signal owned by operators
and must be honored. No new external input or privilege surface is introduced.

## 9. Performance, memory and operational implications

The generated column and partial index already exist; extending the function
changes derivation cost only marginally. Creation-time normalization adds one
insert into `operations_audit` per folded creation. The migration must be
measured on a populated disposable database because PostgreSQL generated columns
depend on the function and may require a rewrite.

## 10. Implementation, migration and recovery

Implementation requires a forward migration after the current highest migration
(re-verified at implementation time), an update to
`resolve_or_create_release`, alignment of
`scripts/ops/fold-duplicate-releases.sh` and
`scripts/ops/normalize-studio-titles.sh`, and database/ingest tests. Rollout is
gated on owner acceptance of D1, D2 and D3 and on the Track A baseline.
Recovery: the migration is forward-only; a superseding migration can restore a
narrower vocabulary, and audit rows preserve the raw observed titles.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0062-C01 | `api/tests/database.rs::release_canonical_key_folds_brackets_and_dashes_and_preserves_performance_markers` | Bracketed/dash editions and year/catalog-number tags fold; `(Live)`, `[Live]`, `- Live`, `(Live Remaster)` and `[Acoustic]` do not | Passed 2026-12-09 |
| V02 | ADR-0062-C02 | `release_edition_variants_fold_into_the_canonical_release` earlier-year guard plus the pre-existing exact-title reissue contract | Decorated cross-year folding only relaxes forward; an earlier-year decorated release does not fold backward | Passed 2026-12-09 |
| V03 | ADR-0062-C03 | `api/tests/ingest.rs::adr_0062_creation_time_studio_title_normalization_is_audited` | Clean studio title stored on creation and `release.title_normalized` audited; raw title retained in the audit detail | Passed 2026-12-09 |
| V04 | ADR-0062-C04 | `make contracts-check` | No `/api/v1` wire schema change | Passed 2026-12-09 |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0058](0058-release-edition-folding.md) | Accepted amendment of the canonical-key vocabulary, the creation-time fold guard and the creation-time normalization rule; the reciprocal `amended_by` link is recorded on ADR-0058. |
| Related | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Membership and audio resolution after a fold. |
| Evidence | `api/migrations/0092_release_edition_folding.sql` | Observed parenthesized-only derivation (defect F-11). |
| Evidence | `api/src/store/catalog.rs::resolve_or_create_release` | Observed year guard and creation behavior (defect F-11). |
| Evidence | `scripts/ops/fold-duplicate-releases.sh`, `scripts/ops/normalize-studio-titles.sh` | Operator surfaces that must stay aligned. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-09 | Proposed | Coding agent (remediation plan DR-00) | Authored from the 2026-12-09 ingestion duplication detection review |
| 2026-12-09 | Accepted | Owner (Steven) | Owner instruction: 'proposals are accepted. proceed.'; implementation applies D1, D2(b) and D3 |

Accepted by the owner on 2026-12-09 with implementation proceeding on D1, the
guarded reissue-year relaxation (D2(b)) and creation-time title normalization
(D3). Verification remains tracked in section 11.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The owner accepted it on 2026-12-09 and
implementation landed the same day as migration 0096 plus the guarded fold and
creation-time normalization covered by section 11; the API prechecks passed on a
disposable database. A populated production-size migration rehearsal remains
open.
