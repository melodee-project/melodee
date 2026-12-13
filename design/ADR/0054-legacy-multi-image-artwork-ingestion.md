---
id: ADR-0054
title: "Legacy multi-image artwork ingestion with artwork roles"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - catalog
  - artwork
summary: "Ingestion preserves multiple legacy artist and release images by adding an artwork role column (primary vs additional) so extra imagery is stored without replacing the owner's primary artwork."
date_recorded: "2026-12-07"
date_proposed: "2026-12-07"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0009
  - ADR-0049
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-12. Multi-image legacy artwork ingestion with primary/additional roles is implemented and deployed (migration 0090); Admin UI gallery rendering remains a follow-up."
---

# ADR 0054 — Legacy multi-image artwork ingestion with artwork roles

## 1. Context and problem statement

The artwork model introduced by [ADR-0009](0009-storage-and-ingestion.md) and
extended by [ADR-0049](0049-account-profile-and-avatar.md) stores exactly one
current artwork per owner (`artist`, `release`, `track`, later account):
`artwork.import` retires every current row for an owner and inserts one new
revision. Automatic cover attachment during ingestion
(`api/src/ingest/cover.rs`) follows the same rule.

The legacy music library being migrated carries several images per release
directory: one canonical front (`i-01-Front.jpg`, renamed to `cover.jpg` by
the batch-drop migration script) plus additional release imagery
(`i-NN-Front.jpg`, `i-N-SecondaryFront.jpg`), and several artist photographs
per release directory (`i-01-Artist.jpg`, renamed to `artist.jpg`, plus
`i-NN-Artist.jpg` and one `N-Band.jpg`). Observed counts in the production
drop tree on 2026-12-07: 48 `i-N-Artist.jpg`, 29 `i-N-SecondaryFront.jpg`,
6 `i-N-Front.jpg`, 1 `N-Band.jpg`.

The owner directed on 2026-12-07 that these multiple artist and release
images are expected to be ingested into the catalog. Under the
single-current model, importing a second image would retire the first, and
the pruning job would eventually delete retired revisions, so extra imagery
would be lost or invisible. A decision is required for how multiple images
per owner are stored, displayed and pruned.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Multiple legacy artist and release images must reach the catalog | Owner instruction 2026-12-07 (conversation record) | Extra imagery MUST be stored durably, not discarded |
| One primary artwork per owner keeps existing delivery and UI semantics | `api/src/artwork.rs` `current()`; owner-addressed artwork routes | Primary semantics MUST NOT change |
| Automatic attachment is best-effort and never fatal to ingestion | ADR-0009 ingestion boundaries; `attach_release_cover` precedent | Gallery attachment MUST be best-effort |
| Re-running ingestion on the same tree MUST NOT duplicate imagery | Ingest requeue behavior | Additional imports MUST dedupe by content digest |
| Contract changes follow ADR-0016 compatibility rules | `design/ADR/README.md`; ADR-0016 | Additive DTO field only; re-vendor and regenerate bindings |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Import extras as successive revisions | No schema change | Only the latest revision is current; earlier ones are retired and pruned; imagery effectively lost | Rejected |
| Allow multiple non-retired rows without a role column | Minimal change | `current()` would return an arbitrary extra row; delivery and UI semantics break; no way to distinguish primary | Rejected |
| New separate gallery table | Clean separation | Duplicates artwork storage plumbing (variants, pruning, delivery) for a second row type | Not recommended |
| Role column on `artwork` (`primary` / `additional`) | One table, existing variants/pruning/delivery reuse; primary semantics unchanged; extras queryable through the existing owner artwork list | Schema change; admin UI must label roles to make extras discoverable in the UI | Recommended |

## 4. Decision

Accepted (owner approved all ADRs on 2026-12-12; the behavioral direction was
owner-directed):

1. `artwork` gains a `role TEXT NOT NULL DEFAULT 'primary'` column with a
   check constraint allowing exactly `primary` and `additional`.
2. `artwork::import` accepts a role. A `primary` import keeps today's
   replace-current semantics but retires only `primary` rows. An `additional`
   import never retires anything and is deduplicated by owner + role + content
   digest among non-retired rows.
3. `artwork::current` filters to `role = 'primary'`, preserving all existing
   delivery, listener and UI behavior.
4. The existing `GET /api/v1/admin/artworks` owner listing gains a `role`
   field on the artwork DTO (additive, backward-compatible per ADR-0016), so
   additional imagery is inventoried without a new route.
5. Ingestion attaches a legacy gallery best-effort: canonical `artist.jpg`
   remains the artist's primary when unset; every other conventional artist
   photograph (`*Artist.jpg`, `*Band.jpg`) and additional release image
   (`*Front.jpg`, `*SecondaryFront.jpg`) in the release tree is imported as
   `additional` imagery for the resolved artist or release respectively,
   deduplicated, bounded per run, and never fatal.
6. Out of scope: admin UI gallery rendering beyond the existing listing,
   provider-sourced multiple images, track-level galleries, and any change to
   the pruning job (retired `additional` rows are pruned like any retired
   revision; non-retired ones are retained).

## 5. Rationale

The role column is the smallest change that satisfies the owner's direction
without touching delivery semantics: primary artwork keeps its exact current
behavior, extras become first-class stored objects reusing the established
variants, pruning and delivery plumbing, and the existing owner artwork list
already exposes every non-retired row to administrators. Revision chaining was
rejected because the pruning job would erase the imagery the owner explicitly
asked to keep.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0054-C01 | `artwork.role` MUST be constrained to `primary`/`additional` and default to `primary` | V01 migration + database constraint test |
| ADR-0054-C02 | `current()` MUST return only `primary` artwork | V02 |
| ADR-0054-C03 | An `additional` import MUST NOT retire any row and MUST dedupe by owner+role+digest | V03 |
| ADR-0054-C04 | A `primary` import MUST retire only `primary` rows | V04 |
| ADR-0054-C05 | Legacy gallery attachment MUST be best-effort and MUST NOT change ingest outcomes | V05 |
| ADR-0054-C06 | Re-ingesting an unchanged tree MUST NOT create duplicate `additional` rows | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Legacy multi-image artist and release photography is preserved in the
  catalog as required.
- Delivery, listener and UI behavior for primary artwork is untouched.
- Extras are inventoried today through the existing admin artwork list.

### Negative consequences and risks

- The admin UI currently renders one artwork per owner; additional rows appear
  in listings without a dedicated gallery view (accepted; UI follow-up).
- `additional` rows count against storage budget pruning only via the existing
  variant pruning job; bounded ingestion caps per-run work.

### Compatibility and product behavior

Additive schema column with default; additive DTO field. Wire behavior of
existing operations is unchanged (ADR-0016 MINOR). New product behavior:
automatic ingestion of legacy additional imagery, owner-directed 2026-12-07.

## 8. Security, privacy and data integrity

Ingested gallery images pass the same image verification (format, resolution
floor, identity checks via the existing source verification) as covers.
Storage, pruning and delivery reuse the audited artwork plumbing. No new
trust boundary: additional imagery is server-side operator-visible content
like primary artwork; the admin capability gate on `GET /api/v1/admin/artworks`
is unchanged.

## 9. Performance, memory and operational implications

Per release run the gallery scan is one directory listing plus bounded
verification/import (cap 32 files). Dedupe avoids re-publishing identical
bytes on requeues. No measurable impact expected on ingestion latency for
single-image trees (one extra directory listing).

## 10. Implementation, migration and recovery

Migration `0090` adds the column, constraint and a partial index; additive and
backward-compatible. Rollback is dropping the column and constraint (no
behavior depends on it for primary semantics). Implementation lives in
`api/src/artwork.rs`, `api/src/ingest/cover.rs`, `api/src/ingest/pipeline.rs`
and the owner artwork DTO; consumers re-vendor and regenerate bindings per
ADR-0016.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0054-C01 | `scripts/adr.py check` + migration applied under disposable-DB harness | Constraint rejects other values | Migration applied under disposable cluster and in production (83 current); constraint rejection not individually exercised |
| V02 | ADR-0054-C02 | Database-suite artwork tests with an additional row present | `current()` returns primary only | Planned |
| V03 | ADR-0054-C03, C06 | Database-suite double-import of identical bytes | One non-retired additional row | Planned |
| V04 | ADR-0054-C04 | Database-suite primary replace with extras present | Extras untouched, primary retired | Planned |
| V05 | ADR-0054-C05 | Ingestion tests with gallery files present and with corrupt gallery files | Ingest outcome unchanged; failures audited | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| related | [ADR-0009](0009-storage-and-ingestion.md) | Storage and ingestion boundaries this record operates within |
| related | [ADR-0049](0049-account-profile-and-avatar.md) | Artwork owner-kind extension precedent |
| related | [ADR-0016](0016-ecosystem-versioning.md) | Compatibility classification for the additive DTO field |
| requirement | Owner instruction 2026-12-07 | Multiple legacy artist/release images must be ingested |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-07 | Proposed | Coding agent on owner instruction | Owner directed that multiple legacy artist and release images are expected to be ingested into the catalog; schema/design details presented for acceptance |
| 2026-12-12 | Accepted | Project owner | Owner instruction: all ADRs are approved. Admin UI gallery rendering remains a follow-up. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The role-column design is accepted; admin
UI gallery view remains follow-up work.