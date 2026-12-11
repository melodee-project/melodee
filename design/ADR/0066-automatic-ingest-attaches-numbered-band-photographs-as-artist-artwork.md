---
id: ADR-0066
title: "Automatic ingestion attaches numbered band photographs as artist artwork"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - catalog
  - artwork
summary: "Watcher-created ingest jobs attach the resolved Release's main-Artist artwork from a conventional artist.jpg or a numbered band photograph (band.jpg, bandNN.jpg, band NN.jpg) in the candidate's own tree or the cover roots' direct children, promoting the first verifiable candidate to primary when the Artist has no current artwork and importing the conventional photographs as additional gallery imagery; manual ingestion is unchanged."
date_recorded: "2026-12-11"
date_proposed: "2026-12-11"
date_accepted: "2026-12-11"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-11 session: \"first lets ensure that 'BandXX.jpg' also gets picked up as artist images as seen /mnt/fileserver_incoming/complete/Monstrosity (USA)\"."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-11 session selecting this direction."
supersedes: []
superseded_by: []
amends:
  - ADR-0065
amended_by: []
refines: []
related_adrs:
  - ADR-0004
  - ADR-0009
  - ADR-0018
  - ADR-0054
  - ADR-0064
  - ADR-0065
legacy_ids: []
qualification: "Accepted on owner direction the same day it was recorded. Activates the ADR-0054 attachment path for watcher-created jobs; ADR-0054 itself remains Proposed pending owner acceptance of that record."
---

# ADR 0066 — Automatic ingestion attaches numbered band photographs as artist artwork

## 1. Context and problem statement

The 2026-12-11 production drop `Monstrosity (USA)` lays a discography out as a
band-photograph pair (`Band 01.jpg`, `Band 02.jpg`) at the discography root
with one subdirectory per album. The owner expects those photographs to become
the Artist's images during automatic ingestion.

Three gaps stand between that expectation and the running system:

1. **The attachment path is dormant.** Artist-artwork and legacy-gallery
   attachment ([ADR-0054](0054-legacy-multi-image-artwork-ingestion.md)) are
   only reachable through the combined pipeline entry point
   `ingest_release_with_artwork`, which has no caller. Watcher-created jobs
   ([ADR-0004](0004-automatic-ingest.md)) run the fenced pipeline and attach
   only the Release cover. Production confirms the dormancy: the artwork table
   holds 14,313 Artist rows, every one `upload`, and zero `auto_ingest` Artist
   artwork of any role.
2. **Numbered band photographs are not a known convention.** The gallery
   classifier recognizes names containing `artist` or ending in `band.jpg`;
   `Band 01.jpg` matches neither, and the primary candidate list is exactly
   `artist.jpg`/`Artist.jpg`.
3. **The discography root is outside the candidate tree.** Album subdirectories
   are the ingest candidates, so the band photographs beside them are invisible
   unless the search widens. [ADR-0065](0065-automatic-cover-detection-release-root.md)
   already carries the candidate's ancestors within the drop as cover roots for
   Release covers, but its constraint ADR-0065-C05 deliberately kept the
   artist-artwork and legacy-gallery attachments at source-root scope.

[ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) makes
this time-critical in the same way as for Release covers: once the album
directories are consumed, a band photograph not detected during ingestion is
gone from the drop.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| `Band 01.jpg`-style photographs become Artist images during automatic ingestion | Owner instruction 2026-12-11 | Numbered band photographs are a recognized artist-image convention |
| The photograph must actually render as the Artist's image | `artwork::current` serves only `role = 'primary'` (ADR-0054) | With no current Artist artwork, the first verifiable candidate is promoted to `primary`; additional-only attachment would keep showing the placeholder |
| The discography-root photograph must be visible to album candidates | [ADR-0065](0065-automatic-cover-detection-release-root.md) cover roots | Artist-image search widens to cover roots, replacing the ADR-0065-C05 artist-scope clause |
| No sibling artist's or release's imagery may leak in | Shared drop tree; [ADR-0065](0065-automatic-cover-detection-release-root.md) | Direct-children-only search of cover roots; unchanged verification floor |
| Owner-set artwork is never replaced; attachment is best-effort | ADR-0054; existing cover contract | Unchanged attachment rules; failures never fail ingestion |
| Multiple legacy images are preserved without replacing primary artwork | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Conventional photographs are additionally imported as `additional` imagery, deduplicated by owner + role + content digest |
| Only automatic ingestion of watcher candidates changes | [ADR-0004](0004-automatic-ingest.md); [ADR-0065](0065-automatic-cover-detection-release-root.md) | Manual ingestion keeps today's behaviour exactly |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add the band-photo naming only | Smallest diff | The attachment path is dormant in watcher jobs; the photographs would still never be attached | Rejected |
| Attach band photographs as `additional` gallery imagery only | Reuses ADR-0054 verbatim | `artwork::current` serves only primary artwork, so the Artist page keeps the placeholder; the owner's "picked up as artist images" expectation fails visibly | Rejected |
| Scan the full subtree of every cover root for band photographs | Finds photographs at any ancestor depth | A sibling release's or nested collection's band photograph would leak into this Artist; unbounded false positives in a shared drop | Rejected |
| Resolve artist imagery in the watcher scan and pass files through the job payload | Detection sits with the scan | The watcher does not resolve canonical Artist identity; only ingestion resolves the Release's main Artist; payload would carry unverified image bytes | Rejected |
| Wire the dormant combined entry point into the watcher path unchanged | Reuses existing code | It supplies no cover roots, so discography-root photographs stay invisible; it duplicates the fenced pipeline's post-commit step | Rejected |
| Wire artist-artwork and gallery attachment into the watcher path after the Release-cover step, searching the source tree and the cover roots' direct children, with primary promotion | Bounded, inbound-fenced, sibling-safe; reuses ADR-0065 roots and the whole verification floor; composes with ADR-0064 consumption | Photographs deeper than a cover root's direct children are still missed (operator upload remains) | Selected |

## 4. Decision

Watcher-created ingest jobs attach the resolved Release's main-Artist artwork
after the Release-cover step, best-effort and audited, when the run committed a
domain effect:

1. **Recognized artist-image names.** A conventional artist photograph is
   `artist.jpg`/`Artist.jpg` or a **numbered band photograph**: a name whose
   stem is `band` optionally followed only by digits and the separators space,
   hyphen or underscore (`band.jpg`, `band01.jpg`, `Band 02.jpg`,
   `band-03.jpeg`), case-insensitive, with a supported image extension. Names
   such as `bandicoot.jpg` are not band photographs. The existing gallery
   conventions (names containing `artist`, names ending in `band.jpg`) are
   unchanged.
2. **Primary promotion.** When the resolved Release's main Artist has no
   current primary artwork, the first verifiable candidate in preference order
   is attached as `primary` `auto_ingest` artwork: within each root,
   `artist.jpg`/`Artist.jpg` first, then band photographs sorted by name; the
   candidate's own tree is searched before each cover root, nearest root first.
   If candidates exist but none verifies, the outcome is a reported failure
   (`cover.invalid`); if none exists, nothing happens. Owner-set artwork is
   never replaced, and a second album of the same artist observes the existing
   artwork (`already has current artwork`).
3. **Legacy gallery.** Every recognized conventional artist photograph and
   additional release image in the candidate's own tree and the cover roots'
   direct children is imported as `additional` artwork for the Artist or
   Release, deduplicated by owner + role + content digest, bounded per run, and
   never fatal, exactly as [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md)
   defines.
4. **Cover roots.** Artist-image search reuses the ADR-0065 `coverRoots`
   payload and resolution: inbound-relative, symlink-refusing, drop-root
   excluded, unresolvable roots skipped. Only **direct children** of a cover
   root qualify; every candidate passes the same verification floor (re-opened
   without following symlinks, hard byte bound, decode, minimum resolution).
5. **Auditing.** The primary outcome is audited as `ingest.artist_artwork`
   (attached / already present / none / failure reason); a gallery that
   attached at least one image is audited as `ingest.artist_gallery` with its
   count. Every failure path is reported and ignored, never fatal to
   ingestion.

This record **amends [ADR-0065](0065-automatic-cover-detection-release-root.md)**:
constraint ADR-0065-C05's clause that "the artist-artwork and legacy-gallery
attachments MUST keep their existing source-root scope", and the matching
sentence of its section 4, are replaced by this record. ADR-0065 remains
Accepted for its unaffected provisions (Release-cover detection, cover-root
resolution, payload shape, manual-ingest exclusion). Manual ingestion receives
no cover roots and keeps its current behaviour, which includes no automatic
artist-artwork attachment; the dormant combined entry point is unchanged.

## 5. Rationale

The owner's convention places the band's photographs beside the album
directories, so a direct-children search of the candidate's ancestors finds
them while remaining structurally unable to reach a sibling's imagery — the
same decisive boundary ADR-0065 established for Release covers. Primary
promotion is what makes the attachment visible: delivery and UI render only
current primary artwork, so an additional-only result would leave the Artist
page on its placeholder and fail the owner's expectation. Reusing the cover
roots, the verification floor and the best-effort audited shape means this
adds no new trust boundary and no new failure mode to ingestion.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0066-C01 | A numbered band photograph (stem `band` plus optional digits and space/hyphen/underscore separators, case-insensitive, supported image extension) MUST be recognized as an artist photograph in both the primary candidate list and the legacy-gallery classifier; names that merely start with `band` followed by other text MUST NOT qualify. | V01 |
| ADR-0066-C02 | Automatic primary Artist artwork MUST attach only when the Artist has no current primary artwork, MUST choose the first verifiable candidate in the defined preference order (artist names, then band photographs, source tree before cover roots), and MUST never replace owner-set artwork. | V02, V03 |
| ADR-0066-C03 | Artist-image search through a cover root MUST consider only that root's direct children, MUST resolve roots inside the inbound tree with symlink refusal, and MUST apply the same verification floor as ADR-0065-C03. | V02, V03 |
| ADR-0066-C04 | Legacy-gallery attachment MUST import recognized conventional artist photographs and additional release images from the source tree and cover roots' direct children as `additional` artwork, deduplicated by owner + role + content digest and bounded per run, per ADR-0054. | V03 |
| ADR-0066-C05 | Artist-artwork and gallery attachment MUST be best-effort and audited (`ingest.artist_artwork`, `ingest.artist_gallery`); no failure path MAY fail the ingest job. | V03 |
| ADR-0066-C06 | Manual ingestion and candidates directly under the drop root MUST behave exactly as before this decision, including receiving no cover roots. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Discography drops with band photographs beside the album directories give
  their Artist a primary image and a gallery during automatic ingestion; the
  Admin UI and public artwork route show real imagery instead of the
  placeholder.
- The fix composes with [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md)
  and [ADR-0065](0065-automatic-cover-detection-release-root.md): imagery is
  published to storage before the drop directories are consumed, and the same
  bounded cover-root mechanism serves Release and Artist imagery.

### Negative consequences and risks

- A band photograph chosen as primary is also imported as `additional`
  gallery imagery (deduplication is per owner + role), so one photograph can
  appear twice in the administrative inventory. Consciously accepted: it
  matches ADR-0054's dedup semantics and keeps the gallery complete.
- Every album of a discography audites the Artist outcome (`already has current
  artwork` after the first), mirroring the per-candidate Release-cover audits;
  discographies are audit-noisier but fully traceable.
- Photographs deeper than a cover root's direct children (for example
  `<band>/Scans/Band 01.jpg`) are still not detected; the operator upload path
  remains.

### Compatibility and product behavior

- No API contract change (job payloads and audit actions are internal and
  additive), no schema change, no UI change. Unattended behaviour extends:
  watcher candidates now attach Artist artwork. Artists ingested before this
  change keep their state; their imagery can be supplied by owner upload or by
  re-ingesting a release whose tree carries the photographs.

## 8. Security, privacy and data integrity

Cover roots never leave the inbound root and are resolved with the same
symlink-refusing resolver as every other watcher path. Direct-children-only
selection bounds the search to the candidate's own release lineage, so a
sibling release's or another artist's photograph cannot leak in. Every
candidate keeps the full verification floor (O_NOFOLLOW re-open, byte bound,
decode, resolution floor), so a hostile or corrupt image cannot become
artwork. Owner-set artwork remains untouchable by automatic paths, and primary
promotion is identity-based: only an Artist with no current primary artwork
receives one.

## 9. Performance, memory and operational implications

The added work per watcher ingest job is one bounded directory listing per
searched root plus the verifications that already run for Release covers —
negligible against discovery and publication. The gallery remains bounded per
run. Observability gains two audited action shapes (`ingest.artist_artwork`,
`ingest.artist_gallery`) alongside the existing `ingest.cover`.

## 10. Implementation, migration and recovery

Implementation lives in the API ingest path (`api/src/ingest/cover.rs` for the
naming convention, candidate preference and attachment;
`api/src/job_handlers.rs` for the watcher-path wiring and audits) plus
migration `0098_artwork_current_owner_primary_index.sql`. The migration is a
schema prerequisite: migration 0020's `artwork_current_owner_idx` enforced one
non-retired artwork row per owner regardless of role, so any additional gallery
import failed with a unique-constraint violation once the owner held a current
row; the index is recreated scoped to `role = 'primary'`, preserving single
primary-per-owner uniqueness while allowing the ADR-0054 additional gallery to
accumulate. There is no configuration; a pre-change job payload simply carries
no `coverRoots` and the artist-artwork step finds nothing new. Code rollback is
a revert; migration 0098 is forward-only and strictly relaxes uniqueness, so
restoring the previous index on a database that accumulated additional artwork
would be rejected and the scoped index stays in force. Recovery for artists
ingested before the change remains the owner artwork upload path.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0066-C01 | Unit tests: band-photo name classification (`band.jpg`, `band01.jpg`, `Band 02.jpg`, `band-03.jpeg` qualify; `bandicoot.jpg`, `band live.jpg` do not); gallery classifier unchanged for legacy names | Classification matches the convention exactly | `cover` unit tests |
| V02 | ADR-0066-C02, C03 | Unit tests: candidate preference (artist names before band photographs, source tree before cover roots, name order within a root) and direct-children-only reach into a cover root | Preference and boundary hold on a scratch tree | `cover` unit tests |
| V03 | ADR-0066-C02..C05 | Disposable-DB watcher scenario: discography drop with `Band 01.jpg`/`Band 02.jpg` beside the album directory | Artist primary artwork from `Band 01.jpg`, `Band 02.jpg` as additional gallery, audits recorded; a second album observes the existing artwork | `tests/ingest.rs` |
| V04 | ADR-0066-C06 | Existing flat-candidate and manual-ingest suites unchanged; manual path review | No behaviour change | existing suites |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0065](0065-automatic-cover-detection-release-root.md) | Replaces the artist-artwork source-root scope clause (ADR-0065-C05) with cover-root artist-image search; all other ADR-0065 provisions stand |
| Related | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Defines the primary/additional roles, gallery conventions and dedup semantics this record activates for watcher jobs; that record remains Proposed |
| Related | [ADR-0004](0004-automatic-ingest.md) | Watcher discovery and candidate granularity that produce the discography candidates |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built pipeline record; artist-artwork attachment stays a best-effort post-commit step |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Ancestor cleanup removes the discography root after consumption, making ingestion-time imagery pickup necessary |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Source custody and bounded, recoverable filesystem work |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-11 | Proposed and Accepted | Project owner | Owner instruction in the 2026-12-11 session: "first lets ensure that 'BandXX.jpg' also gets picked up as artist images as seen /mnt/fileserver_incoming/complete/Monstrosity (USA)". The instruction selects the direction; the record documents the wiring, naming, promotion and cover-root-scope consequences required to make it work. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is an ordinary accepted decision
record. Two items remain outside this record: [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md)
stays `Proposed` — owner acceptance of that record is a separate decision, and
this record activates its attachment path for watcher jobs without accepting
it; and the dormant combined pipeline entry point (`ingest_release_with_artwork`)
is left unchanged for callers without watcher context. Artists already ingested
without imagery are not retrofitted. No other unresolved decisions.
