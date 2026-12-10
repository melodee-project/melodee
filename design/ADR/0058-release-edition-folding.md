---
id: ADR-0058
title: "Canonical release identity with edition-suffix folding"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - catalog
  - identity
  - ingestion
summary: "Release identity matches on an edition-stripped canonical title key so remaster/deluxe/year/catalog-number suffixes fold into the canonical release instead of creating duplicate releases; existing duplicates fold via the ADR-0056 resolution machinery."
date_recorded: "2026-12-10"
date_proposed: "2026-12-10"
date_accepted: "2026-12-10"
date_rejected: null
date_superseded: null
decision_authority: "owner (Steven)"
decision_reference: "Owner approval of ADR-0058 as proposed, including the section 4.1 suffix vocabulary, keeping live-album distinction via the release_kind guard, and the earliest-ingested canonical-member rule; recorded from the owner instruction 'approved' in the 2026-12-10 working session"
status_authority: "owner (Steven)"
status_reference: "Owner instruction 'approved' in the 2026-12-10 working session"
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0062
refines: []
related_adrs:
  - ADR-0052
  - ADR-0056
legacy_ids: []
qualification: "Accepted by owner 2026-12-10; amended the same day twice by owner direction: the fold prefers the original studio title, decorated survivors are normalized, and the owner approved the catalog-wide normalization of non-duplicate decorated releases. Analysis evidence: production duplicate audit 2026-12-10 found 32 duplicate release groups, all edition-suffix or catalog-number variants (example: Billy Joel, The Stranger, 1977, three releases). Implementation and verification status tracked in section 11."
---

# ADR 0058 — Canonical release identity with edition-suffix folding

## 1. Context and problem statement

Release identity in `api/src/store/catalog.rs` (`resolve_or_create_release`)
matches on exact `title_key` (a normalized, case/punctuation-folded title)
plus `main_artist_id` and `release_kind`. Any decoration that survives
normalization creates a distinct release: `(2013 REMASTERED)`, `(RL)`,
`(Deluxe)`, `(2015 REMASTERED PBTHAL 24/96)`, `(9086-11051-2)` (a catalog
number leaked from a folder name), `(1968)` (a year tag). A production audit
on 2026-12-10 found 32 duplicate release groups, every one an edition or
format variant of the same album (same artist, same album title stem, same
original year). The Billy Joel case shows three separate releases of *The
Stranger* (1977).

The owner has directed that duplicate releases be resolved by merging,
replacing or whacking on audio quality. ADR-0056 already provides the
resolution machinery (merge/replace/quarantine with audit) for membership
variant conflicts, but it only engages once tracks resolve to different
releases; it does not prevent the duplicate release rows from being created
at ingest, and it has no release-level fold path for already-created
duplicates.

Without a decision, duplicate releases keep accumulating with every
migration batch and re-scan, the Reports views double-count releases, and
family members see the same album several times.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Resolve duplicate releases by merge/replace/whack on audio quality | Owner instruction 2026-12-08/2026-12-10 | Fold must reuse ADR-0056 resolution semantics and audit |
| Never create duplicate release rows for edition variants | Owner-directed 2026-12-10 | Creation-time matching must fold edition suffixes |
| ADR-0016 contract compatibility | [0016-ecosystem-versioning.md](0016-ecosystem-versioning.md) | Internal identity change only; no wire change expected |
| Catalog identity is a governed area | [README.md](README.md) policy | This record is the governing assessment |
| Never lose or silently delete tracks | ADR-0056 invariant | Fold must re-home tracks, never drop them |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| A. Strengthen `search_key()` normalization globally | Single code path | Changes search behavior and `title_key` semantics beyond identity; wider blast radius | Not recommended |
| B. Separate canonical match key used only for release identity + one-shot retro fold | Contained; search unaffected; existing duplicates cleaned once | One extra derived column and a fold pass | Recommended |
| C. Manual review queue for every duplicate group | Maximum safety | 32 groups now, growing with every batch; owner has already directed auto-resolution by quality | Rejected by owner direction |
| D. Do nothing; rely on ADR-0056 track-level resolution | No new code | Duplicates still create release rows; release-level double counting persists | Not recommended |

## 4. Decision

Accepted by the owner on 2026-12-10 as proposed:

1. **Canonical match key.** Release identity matching uses an
   edition-stripped canonical title key in addition to the existing
   `title_key`. The canonical key strips, from the normalized title:
   trailing parenthesized edition tags (remaster(ed), rl, edition, deluxe,
   reissue, anniversary, expanded, bonus, version), trailing parenthesized
   years, and parenthesized catalog numbers of the form
   `\d{3,}-\d+-\d+`. Performance markers — `live`, `acoustic`, `unplugged`,
   `concert`, `tour` — are explicitly **not** stripped: they denote a
   different recording, and `release_kind` (values `real`/`virtual`) does not
   distinguish them. The canonical key is derived and stored alongside
   `title_key`; it is not user-visible and not part of any API wire schema.
2. **Creation-time fold.** `resolve_or_create_release` matches an existing
   non-retired release when `main_artist_id`, `release_kind`, the canonical
   key agree, and `original_year` is equal or one side is null. On match the
   new release is not created; tracks resolve into the canonical release and
   ADR-0056 variant machinery handles membership/audio conflicts
   (merge, replace on higher quality, quarantine on ambiguity).
3. **Retro fold pass.** A one-shot, idempotent maintenance operation finds
   existing duplicate groups (same artist, kind, canonical key, compatible
   year) and picks the canonical member by **original studio title first**
   (owner direction 2026-12-10: the discography must match external
   discography references, which carry the original studio album names): the
   member whose title is the clean studio title (`title_key` equals its
   canonical key) is preferred; among members without a clean title, the
   earliest-ingested member wins unless another has strictly higher-quality
   audio for a majority of its title-matched tracks. Tracks are re-homed per
   ADR-0056 semantics and the losers are retired with an audit entry. It runs
   as an explicit operator command, not automatically in the background.
4. **Survivor title normalization.** A fold survivor whose title still carries
   edition decoration (no clean-title member existed in the group) is renamed
   to the stripped studio title in display form, preserving case, in the same
   transaction; an active editorial `title` lock suppresses the rename and is
   reported instead. Every rename is audited (`release.title_normalized`).
   The owner approved the catalog-wide normalization of non-duplicate
   decorated releases the same day ("I want the original studio name. the
   only thing I want from 'deluxe' or any re-issue/re-master is the update
   quality tracks and the additional tracks included in the re-issue/re-master
   appended to the original release."); it runs via
   `scripts/ops/normalize-studio-titles.sh` under the same lock, audit and
   idempotency constraints. Re-issues contribute only higher-quality audio
   (ADR-0056 replace) and appended additional tracks; the studio title is
   what survives.
4. **Guard rails.** Never fold across different `release_kind`; never fold
   across differing non-null `original_year`; never delete tracks or audio
   objects; every fold writes an audit entry naming both releases and the
   resolution.

Out of scope: search behavior changes, album art role changes (ADR-0054),
cross-artist deduplication, and any wire/API change.

## 5. Rationale

Option B contains the change to identity resolution only, leaves search and
wire behavior untouched, and reuses the already-accepted ADR-0056 resolution
machinery and audit trail, which the owner has directed be used for quality-
based resolution. The suffix vocabulary is conservative: only clearly
edition/format decorations are stripped, and the year and kind guards prevent
folding genuinely different editions released in different years (e.g. a
2021 remix that is legitimately its own release).

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0058-C01 | Release identity matching MUST NOT fold across different `release_kind` or different non-null `original_year`. | V01 |
| ADR-0058-C02 | Fold MUST re-home every track of a retired duplicate; no track or audio object MAY be deleted by folding. | V02 |
| ADR-0058-C03 | Every fold MUST write an audit entry naming both releases and the resolution. | V03 |
| ADR-0058-C04 | The canonical key MUST NOT appear in any API wire schema or user-visible surface. | V04 |
| ADR-0058-C05 | The retro fold pass MUST be idempotent and operator-invoked. | V05 |
| ADR-0058-C06 | Survivor title normalization MUST preserve display case, MUST respect an active editorial `title` lock and MUST be audited. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

Edition-variant duplicate releases stop accumulating; release counts in
Reports become truthful; family members see one row per album.

### Negative consequences and risks

A legitimately distinct edition that shares artist/kind/canonical-key/year
could be folded into the canonical release (accepted risk; the year guard
covers the common distinct-edition case, and ADR-0056 quarantine covers
audio conflicts). The suffix vocabulary may need later extension; extensions
are additive and do not change identity semantics for already-folded groups.

### Compatibility and product behavior

Internal identity only. No OpenAPI change expected; if any response shape
gains a field, it is an additive MINOR change per ADR-0016. Existing
duplicate rows are retired, not deleted; history remains inspectable.

## 8. Security, privacy and data integrity

No new trust boundary. Folding runs with the existing job/service
credentials; audit entries preserve accountability. Retired releases remain
recoverable (retirement, not deletion).

## 9. Performance, memory and operational implications

Creation-time fold adds one indexed lookup on the canonical key per release
resolution; negligible at current scale. The retro pass scans releases once
(group by canonical key) and re-homes tracks for 32 groups now; it must stay
within the existing job slot budget (ADR context: 8 slots optimal on this
host).

## 10. Implementation, migration and recovery

Sequence: (1) migration adds the canonical key column and backfills;
(2) `resolve_or_create_release` matches on it; (3) operator-invoked retro
fold command; (4) verification. Rollback: the column is additive and unused
by reads other than identity matching; reverting the match logic restores
prior behavior without data loss.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | Unit tests: different kind/year never fold | Pass | Planned |
| V02 | C02 | Integration test: fold re-homes all tracks; row counts preserved | Pass | Planned |
| V03 | C03 | Audit table contains one entry per fold | Pass | Planned |
| V04 | C04 | OpenAPI diff shows no new fields | Pass | Planned |
| V05 | C05 | Run retro pass twice; second run is a no-op | Pass | Planned |
| V06 | C06 | Locked survivor is skipped and reported; renamed survivors carry the clean studio title with original case; audit rows exist | Pass | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| related | [0052-membership-variant-conflict-review.md](0052-membership-variant-conflict-review.md) | Track-level variant review this fold feeds into |
| related | [0056-auto-variant-conflict-resolution.md](0056-auto-variant-conflict-resolution.md) | Provides the merge/replace/quarantine resolution and audit reused by folding |
| related | [0016-ecosystem-versioning.md](0016-ecosystem-versioning.md) | Contract compatibility classification for any additive change |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-10 | Proposed | Coding agent (Steven's session) | Owner directed duplicate resolution by quality on 2026-12-08/2026-12-10; this record proposes the identity mechanism. |
| 2026-12-10 | Accepted | Owner (Steven) | Owner instruction "approved" in the 2026-12-10 working session, covering the proposal as written including section 14's open questions. |
| 2026-12-10 | Amended | Owner (Steven) | Owner direction in the 2026-12-10 working session: "I want release titles to be as close to the original studio release as possible… having a discography of a artist/band that matches other discography references, most only have the original studio album names." Amends the retro-fold canonical-member rule (studio title first) and adds survivor title normalization (sections 4.3, 4.4, constraint C06). Authorization recorded in design/evidence/adr-governance/authorizations.json. |
| 2026-12-10 | Amended | Owner (Steven) | Owner direction in the 2026-12-10 working session: "again I want the original studio name. the only thing I want from 'deluxe' or any re-issue/re-master is the update quality tracks and the additional tracks included in the re-issue/re-master appended to the original release." Approves the catalog-wide normalization of non-duplicate decorated releases (section 4.4) and restates the merge semantics: better audio replaces, additional tracks append, studio title survives. Authorization recorded in design/evidence/adr-governance/authorizations.json. |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. The owner approved the proposal on
2026-12-10. Implementation evidence then required one correction, recorded
here for transparency: the original draft listed live variants in the strip
vocabulary, justified by the `release_kind` guard. Production inspection on
2026-12-10 showed `release_kind` only ever takes `real`/`virtual` (migration
0001), so the guard does not protect live albums, and the catalog contains
real collisions of that shape (`Ummagumma (Live)` vs the 1969 studio
`Ummagumma`; `Songs In the Attic (Live)`). Section 4.1 therefore excludes
performance markers from the vocabulary. This narrows folding; it does not
expand it, and no approved duplicate group in the 2026-12-10 audit involved a
performance marker.

Later the same day the owner directed the studio-title-first canonical rule
and survivor title normalization (sections 4.3, 4.4); the dry-run of the
original earliest-ingested rule showed survivors such as "The Stranger
(2013 REMASTERED)" would keep decorated titles, which the owner rejected in
favor of matching external discography references. The owner then approved
the catalog-wide normalization of non-duplicate decorated releases (section
4.4), restating that re-issues contribute only higher-quality audio and
appended additional tracks. No outstanding owner questions.