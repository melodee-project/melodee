---
id: ADR-0090
title: "Automatic single-file CUE splitting and sidecar metadata completion during ingestion"
status: Accepted
record_kind: decision
scope: "cross-component"
components:
  - "api"
  - "distribution"
categories:
  - "ingestion"
  - "metadata"
  - "media"
summary: "Automatic ingestion splits a single-file CUE lossless image into per-track MP3s and completes missing release/track metadata from CUE, JSON, NFO, tags, filenames and directory names; the operator-only splitter is retired."
date_recorded: "2026-12-16"
date_proposed: "2026-12-16"
date_accepted: "2026-12-16"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-16 session: 'this should be part of the ingestion process - not a manual tool. I expect Melodee to scan in the incoming directory and process files to get ingested - this includes converting as necessary, setting any missing TAGS that it can parse from sidecar files (like sfv, json files, directory name, etc.).'"
status_authority: "Project owner"
status_reference: "Same owner instruction of 2026-12-16."
supersedes:
  - ADR-0088
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0004
  - ADR-0085
related_adrs:
  - ADR-0009
  - ADR-0018
  - ADR-0060
  - ADR-0077
  - ADR-0078
  - ADR-0084
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-16. Implemented natively in Rust in the current change; unit, media and disposable-database ingest suites pass, including CUE segment publication and re-import reuse. Not released."
---

# ADR 0090 — Automatic single-file CUE splitting and sidecar metadata completion during ingestion

## 1. Context and problem statement

Melodee's accepted ingestion behavior treated a single-file CUE sheet as
metadata evidence only: `api/src/ingest/source.rs` marked several `TRACK`
entries sharing one `FILE` as `single_file` and filtered the sheet out. Such a
release became one album-long Track or opened a `source.incomplete` review
instead of yielding individual Tracks. ADR-0088 addressed that boundary with an
operator-only pre-processing script, `scripts/ops/split-cue-albums.py`, which
had to be run by hand before placing the directory in the drop.

Production also showed a large `source.incomplete` backlog dominated by missing
required metadata: release year, track number, main Artist and release title.
The existing evidence chain read CUE, NFO, M3U/SFV and embedded tags, plus a
release-directory year fallback (ADR-0085), but did not read JSON metadata
sidecars, did not derive Artist/title from the release directory name, and did
not use the lossless CUE image boundaries automatically. Operators were still
expected to pre-split, hand-tag or manually review directories that landing in
the watched drop should have handled.

The owner directed that this belong to normal ingestion, not a manual tool, and
that missing tags be completed from every bounded local sidecar source that can
parse them.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Single-file CUE + lossless image processing is part of automatic ingestion | Owner instruction 2026-12-16 | The ingest pipeline splits the image into per-track published Tracks |
| No manual operator step is required | Owner instruction 2026-12-16 | The operator splitter is retired; watcher and manual ingest both use the pipeline |
| Convert as necessary | D17; [ADR-0077](0077-extended-source-audio-formats.md) | Each segment is normalized to MP3 320 kbps CBR / 48 kHz with per-track tags |
| Complete missing required tags from local sidecars | Owner instruction 2026-12-16 | CUE > JSON > NFO > embedded tags > directory/filename fallbacks |
| Never invent required fields or boundaries | [ADR-0013](0013-quality-assessment.md); [ADR-0085](0085-robust-release-year-discovery.md) | Missing track boundaries, years or Artists still fail/review rather than guess |
| SFV remains inventory/integrity evidence only | Owner instruction mentions SFV; existing source contract | SFV CRCs and filenames never fabricate Artist/title/year |
| Exact-byte reuse must not confuse segment tracks | [ADR-0060](0060-source-digest-exact-byte-reuse.md) | Segment source identity includes the image digest and segment boundaries |
| Watcher completeness accounts for all segments | [ADR-0004](0004-automatic-ingest.md) | Expected committed Tracks equals CUE track count for a valid single-file sheet |
| One shared source image is never quarantined/deleted per track | [ADR-0078](0078-junk-source-deletion-on-ingest.md); [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | Shared image handling is release-scoped, not per-track |
| No new HTTP contract or external service | [ADR-0016](0016-ecosystem-versioning.md) | Internal ingestion behavior only |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep ADR-0088's operator-only splitter | No ingestion change | Owner rejects manual processing; drop still strands single-file CUE albums and metadata gaps | Rejected |
| Split the image into MP3s in a pre-processing step inside the job handler | Reuses whole-file media path | Derives temporary source paths that corrupt review/quarantine/audit semantics and loses exact-byte reuse identity | Rejected |
| Represent CUE segments as first-class Track inputs and encode each segment during publication | Keeps original source path, review evidence, fingerprinting and reuse semantics | Touches media normalization and pipeline identity handling | Selected |
| Add a second external converter/sidecar service | Separate concerns | Violates monorepo boundaries and offline appliance behavior; new runtime dependency | Rejected |
| Accept malformed JSON sidecars as hard errors | Strict parsing | Unrelated JSON files in a release would reject valid audio | Rejected; unfamiliar/malformed JSON yields no evidence |
| Derive tags from SFV CRC/inventory | Uses named sidecar | SFV carries no Artist/title/year facts; inventing them is prohibited | Rejected |

## 4. Decision

1. **Single-file CUE is an ingestion input.** When `source::describe` finds one
   CUE sheet whose `TRACK` entries share one `FILE` and that file is the only
   discovered audio file in the root, it creates one `SourceTrack` per CUE
   track. Each track keeps the shared source path/identity and carries a
   validated `MediaSegment` from `INDEX 01` to the next `INDEX 01` (or image
   end). `INDEX 00` is parsed but is not a cut point. Missing or non-increasing
   `INDEX 01` values are rejected as a malformed CUE rather than guessed.
2. **Segments are converted per track.** The media layer accepts an optional
   segment and encodes only that range to the stored MP3 320 kbps CBR / 48 kHz
   stereo profile, with per-track metadata tags. Output duration is verified
   against the segment duration, not the whole image. A lossy/MP3 single-file
   CUE image is routed to review (`ingest.source_unsupported`) rather than
   re-encoded or deleted.
3. **Segment identity is segment-qualified.** Exact-byte reuse and catalog
   lineage use a deterministic domain-separated digest of the raw image digest
   plus the segment boundaries. The shared image is hashed, probed and decoded
   at most once per ingest run; fingerprint evidence is captured from the
   generated per-track MP3, never the whole image.
4. **Shared image custody remains release-scoped.** A per-track variant decision
   never quarantines or deletes the shared image (ADR-0056/ADR-0078 paths are
   suppressed for segment Tracks). The normal watcher consumption consumes the
   release directory only after every segment Track committed; the scan's
   expected-track count for a valid single-file CUE is the CUE track count.
5. **Sidecar metadata completion.** Source evidence precedence is CUE > JSON >
   NFO > embedded tags > M3U order / filename, with directory metadata as a
   low-confidence fallback after stronger evidence:
   - JSON sidecars are bounded objects providing optional release title, main
     Artist, year/date and a bounded track list (`file`/number/title/artist/disc
     aliases). Malformed or unfamiliar JSON is ignored, not fatal.
   - M3U/M3U8 sidecars are aggregated across every playlist in the release
     root. They provide track order (`#EXTINF` entry order), `#EXTINF` track
     titles, and bounded `#EXTALB`/`#ALBUM`, `#PLAYLIST`, `#EXTART`/`#ARTIST`,
     `#EXTDATE`/`#DATE` and `#EXTYEAR`/`#YEAR` release metadata fallbacks.
     Leading/trailing `Artist - Title` prefixes or suffixes are stripped only
     when the Artist matches known local evidence (including comma-separated
     Artist pairs such as `Oklou, Rob`); otherwise the raw title is kept and no
     Artist is invented.
   - Filename inference reads a leading 1–3 digit track number followed by a
     space, `.`, `-` or `_` separator as the Track position and the remainder as
     the Track title (`01 - O Sol.flac` → 1 / `O Sol`; `02. Waiting For The Band.mp3`
     → 2 / `Waiting For The Band`). It also recognizes `Artist - Album - 01 Title`
     trailing track numbers and `076 .Artist. Title` dotted QOBUZ-style names,
     and applies known-Artist leading/trailing affix stripping. It never
     manufactures an Artist from punctuation.
   - EAC/XLD/EZ-CD `.log` sidecars are decoded as UTF-8/UTF-16 (BOM or
     heuristic) and supply release Artist/title from `Artist / Album`,
     quoted `Artist - "Album"` and English key/value lines as low-confidence
     fallbacks. Plain-text `.nfo` numbered tracklists and DR/quality `.txt`
     sidecars (`Analyzed: Artist / Album`, `FILE: NN. Title`, DR rows ending
     `NN-Title`) supply fallback track numbers/titles and release Artist/title.
     `.accurip` remains validation/track-count evidence only and never invents
     metadata.
   - Directory-name parsing derives a low-confidence Artist, cleaned release
     title and year; an ancestor directory can supply Artist/year up to two
     levels, stopping at inbound boundary names. Year shapes include
     `[YYYY]`, `(YYYY)`, `{YYYY}`, `(YYYY, Label)` / `[YYYY, Label]`, `-YYYY`,
     `_YYYY`, leading/trailing years and dotted `YYYY` tokens; full
     `.YYYY.MM.DD` dates remain excluded. Leading years are removed from the
     fallback title, as are `Artist - YYYY - Album`/`YYYY - Album` year
     separators and trailing format/uploader markers. Structural directories
     (`CD1`, `Disc 2`, `Scans`, `Artwork`, `Covers`, `Booklet`, `tech.info`,
     `Orig. cue`, `Extras`) use the nearest album ancestor for title/Artist/year,
     and a disc number from `CDn`/`Disc n` supplies the disc fallback. A nested
     `Title - Artist` directory whose title/Artist matches its parent is
     recognized in reverse instead of misassigning the Artist. `VA`, `V.A.`,
     `Various Artists`, `VA.` and `QOBUZ.VA.` markers map to the reserved
     Various Artists main Artist.
   - Embedded tag reading adds common release-date aliases (`release date`,
     `releasedate`, `release_date`, `album_release_date`, `originaldate`).
     Multi-artist tag values split on `;` into performer candidates; unanimous
     multi-artist tags use their first component as the main-Artist fallback.
   - Comparable sidecar/tag conflict comparison normalizes typographic
     punctuation (curly vs straight quotes/apostrophes, dash variants,
     whitespace and case) while preserving the chosen display text, avoiding
     false conflicts such as `Robbin'` vs `Robbin’`.
   - SFV remains inventory/integrity evidence only. NFO remains bounded and
     rejects DTD/entities.
6. **Operator splitter retired as a requirement.** ADR-0088 is superseded and
   its historical script/test remain only as superseded repository evidence; no
   operator command is required or documented for single-file CUE releases
   placed in the watched drop.

## 5. Rationale

Segment-as-Track-input is the smallest change that preserves the pipeline's
existing custody, admission, identity, quality, fingerprint and consumption
invariants while making split albums ordinary per-track releases. Encoding each
segment at publication uses the same verified conversion profile and tag writer
as every other accepted source, so no second media path or external tool is
needed. Segment-qualified digests avoid the cross-track collision that a raw
image digest would create in exact-byte reuse. Keeping the original source path
preserves review evidence and prevents one track's decision from moving or
deleting the shared image.

Adding JSON, M3U, log/text, NFO-tracklist, filename and directory metadata
extends the existing bounded evidence chain without weakening the no-invention
rule: stronger conflicting evidence still opens review, weak fallback values
never create conflicts, punctuation-only differences do not cause false
conflicts, and malformed/unfamiliar JSON or logs cannot reject valid audio.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0090-C01 | A valid single-file CUE over the only lossless audio image in a release root MUST produce one Track per CUE `TRACK`, cut at `INDEX 01` boundaries; missing/non-increasing indexes MUST be rejected, never guessed. | V01, V02 |
| ADR-0090-C02 | Each segment MUST be normalized to the stored MP3 320 kbps CBR / 48 kHz stereo profile with per-track tags and verified against its segment duration; a lossy/MP3 image MUST enter review instead of re-encoding or deletion. | V03, V04 |
| ADR-0090-C03 | Segment source identity MUST include the raw source digest and segment boundaries; immutable image facts MUST be inspected at most once per ingest run and fingerprint evidence MUST come from the generated track. | V04, V05 |
| ADR-0090-C04 | Per-track duplicate/variant/junk handling MUST NOT quarantine or delete a shared CUE image; watcher completeness MUST expect one committed Track per segment. | V05, V06 |
| ADR-0090-C05 | JSON, M3U/M3U8, log/text and plain-NFO tracklist metadata MUST be bounded and only complete missing fields after stronger evidence; malformed/unfamiliar JSON or text logs MUST NOT fail ingestion; M3U `#EXTINF`/filename Artist affixes MUST only be stripped when they match known evidence; all playlists in a root MUST be considered; SFV/ACCURIP MUST NOT invent metadata. | V07, V11, V14 |
| ADR-0090-C06 | Filename, directory and ancestor metadata MUST remain low-confidence `.or()` fallbacks that never create conflicts; filename parsing MUST extract leading track number/title shapes, trailing numbered `Artist - Album - NN Title` and dotted `NNN .Artist. Title` without inventing an Artist; directory parsing MUST handle bracketed-label/brace/dotted/leading years, year-title cleanup, structural/disc directories, reversed parent-matched `Title - Artist`, and VA markers; an unparseable tag year MUST NOT block a directory year; ancestor walks MUST stop at inbound boundary names and examine at most two levels. | V08, V12, V13, V15 |
| ADR-0090-C09 | Typographic punctuation/whitespace/case differences MUST NOT create metadata conflicts, while genuinely different comparable values still MUST; embedded release-date aliases MUST fill year and multi-artist `;` tag values MUST supply performer candidates without creating false `track_credits` conflicts. | V15 |
| ADR-0090-C07 | The manual splitter MUST NOT remain an operator requirement; ingestion MUST process single-file CUE releases without an operator command. | V01, V09 |
| ADR-0090-C08 | CUE splitting and metadata completion MUST be implemented natively in the Rust API; ingestion MUST NOT invoke `scripts/ops/split-cue-albums.py`, Python or another scripting runtime for splitting. Only the existing `ffmpeg`/`ffprobe` media tools may be invoked for encoding/probing. | V10 |

## 7. Consequences and trade-offs

### Positive consequences

- Single-file CUE + FLAC albums in the watched drop become normal per-track MP3
  releases without operator intervention.
- Missing metadata from JSON/M3U/log/text/NFO-tracklist/filename/directory/ancestor
  evidence and normalized embedded tags clears many `source.incomplete` cases
  that previously required hand-tagging.
- Published split tracks carry accurate per-track durations, tags, lineages and
  fingerprints; re-imports reuse assets via segment-qualified identities.

### Negative consequences and risks

- A single-file CUE image is decoded once and encoded one track at a time; cost
  scales with the album but remains bounded by the existing media timeouts.
- Directory-name Artist extraction is heuristic on unusual names. It is
  lowest-confidence and never overrides CUE/JSON/NFO/tags.
- Segment tracks from one image share a source path; per-track quarantine is
  intentionally disabled, so a mixed duplicate/missing-track release remains in
  the drop for review rather than losing the shared image.
- Removing the operator script is a behavior change for operators who used it;
  the automatic path replaces it without adding an API operation.

### Compatibility and product behavior

No API contract, schema or migration change. Manual and automatic ingestion both
use the same source/pipeline behavior. Existing catalog rows are unchanged;
future drops gain automatic CUE splitting and sidecar completion.

## 8. Security, privacy and data integrity

CUE/JSON/NFO/M3U/log/text sidecar parsing stays bounded by existing limits
(256 KiB sidecars, 4,096-character lines, 1,000 CUE tracks, 2,000 files/depth
bounds). UTF-16 decoding is bounded to the same read buffer; text/quality
tracklists are parsed only from bounded log/quality formats, never arbitrary
notes.
JSON inserts no provider lookup or network access; only allowlisted fields are
retained. CUE segment ranges are validated against the probed image duration
and output duration; malformed boundaries reject without writing. Shared-image
deletion/quarantine suppression prevents a single track from destroying the
source of the remaining tracks. Segment identity digests are SHA-256
domain-separated so cross-track asset reuse cannot occur.

## 9. Performance, memory and operational implications

The source image is read/hashed and probed/decoded once per ingest run instead
of once per CUE track; each segment is encoded separately using the existing
normalization subprocess bounds. No new tables, migrations, services, ports or
schedules exist. The watcher scan does a lightweight bounded CUE parse to
compute the expected Track count; it does not probe media tags during scanning.

## 10. Implementation, migration and recovery

- `api/src/ingest/source.rs`: CUE `INDEX` parsing, single-file segment
  discovery, JSON metadata parser, directory/ancestor metadata fallbacks,
  expected committed Track count helper.
- `api/src/media/mod.rs`: `MediaSegment`, `MediaTags`, segment normalization,
  segment-qualified source digest, per-track output verification/tags and
  `MediaStep.fingerprint_path`.
- `api/src/ingest/pipeline.rs`: segment-aware `TrackInput`, per-image source
  cache, segment publication, per-track media tags, shared-image custody guards
  and fingerprint path.
- `api/src/job_handlers.rs`: watcher expected Track count uses the source helper;
  empty-directory cleanup is separate in ADR-0091.
- `scripts/ops/split-cue-albums.py` and `tests/test_split_cue_albums.py`:
  historical ADR-0088 evidence only; no longer documented or required for
  ingestion.
- No migration or stored-data transformation. Existing partial reviews can be
  re-evaluated by the ADR-0089 reconciliation job; no source is deleted by the
  pipeline before its Track commits.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C07 | `api/src/ingest/source.rs` unit test `single_file_cue_release_is_split_into_track_segments` | 3 CUE tracks become 3 segments with the shared image path; expected committed Tracks = 3 | Passed |
| V02 | C01 | `single_file_cue_without_indexes_is_rejected_not_guessed` | Missing `INDEX 01` returns `source.sidecar_malformed`, not a guessed cut | Passed |
| V03 | C02 | `api/tests/media.rs` test `cue_segment_is_normalized_to_a_tagged_track_mp3` | Segment output is 320/48k MP3, duration is the segment, tags are written, fingerprint path is the generated track | Passed |
| V04 | C02, C03 | `api/tests/ingest.rs` test `single_file_cue_image_is_split_into_published_tracks_and_reuses_on_reimport` | Two CUE tracks publish distinct assets with segment durations; re-import reuses both | Passed in disposable PostgreSQL harness |
| V05 | C03, C04 | Pipeline review of segment cache, derived digest, quarantine/junk guards and fingerprint path | Shared image is hashed/probed once; no per-track move/delete of the image | Passed by source review and V04 |
| V06 | C04 | `expected_committed_tracks` assertion plus `suite:auto_ingest`/`suite:ingest` watcher consumption | Single-file CUE with N tracks requires N committed Tracks before consumption | Passed |
| V07 | C05 | `json_sidecar_completes_missing_release_and_track_fields` | JSON fills missing title/artist/year/track; malformed JSON returns no evidence | Passed |
| V08 | C06 | `directory_name_parsing_completes_artist_title_and_year` | `[genre] Artist - Title 2026 FLAC ...`, `ABBA - Gold (Christmas) (1996)` and ancestor Artist parse; weak values do not conflict | Passed |
| V09 | C07 | Repository docs/changelog review and source tests | Operators are not required to run the retired splitter; docs describe automatic behavior | Passed |
| V10 | C08 | Repository search over `api/src` for `split-cue`/Python invocation plus code review of `source.rs`/`media/mod.rs`/`pipeline.rs` | Splitting is native Rust using existing media modules; no Python/ops script is invoked | Passed |
| V11 | C05 | `api/src/ingest/source.rs` test `m3u_playlist_fills_missing_track_and_release_metadata` and `m3u_accepts_relative_entries_and_rejects_external_or_escaping_paths` | M3U `#EXTINF` and release directives fill missing metadata as lower-confidence evidence; external/escaping entries stay rejected | Passed |
| V12 | C06 | `api/src/ingest/source.rs` tests `filename_inference_never_invents_an_artist`, `filename_and_leading_directory_year_complete_missing_tags` and `invalid_tag_year_falls_back_to_a_valid_leading_directory_year` | `01 - O Sol.flac` and `02. Waiting For The Band.mp3` supply position/title; `1973 The Tin Man Was A Dreamer` supplies year/title; invalid tag year falls back to the directory year without a release_year conflict | Passed |
| V13 | C06 | Tests `bracketed_label_brace_and_dotted_year_shapes_are_recognized`, `directory_title_cleanup_handles_artist_year_album_and_structural_discs`, `reversed_nested_directory_and_oklou_m3u_aliases_resolve_metadata`, `multiple_m3u_playlists_contribute_titles_and_aliases` | `(YYYY, Label)`, `{YYYY}`, dotted years, `Artist - YYYY - Album`, CD disc fallback, reversed nested Title/Artist and all M3U aliases/playlists resolve correctly | Passed |
| V14 | C05 | Tests `plain_text_nfo_tracklist_completes_titles_and_numbers` and `utf16_log_and_quality_text_fill_artist_album_and_tracklist` | Plain NFO tracklists and UTF-16 log/DR text fill missing release/track metadata as fallbacks | Passed |
| V15 | C06, C09 | Tests `filename_patterns_and_typographic_conflicts_are_normalized`, `various_artists_markers_and_multi_artist_tags_are_recognized`, `media::tags::tests::release_date_key_aliases_supply_the_year` | Trailing/dotted filename patterns parse; curly/straight punctuation does not conflict; VA markers map to Various Artists; date aliases and `;` multi-artist tags complete metadata | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Supersedes | [ADR-0088](0088-single-file-cue-image-splitting.md) | Replaces the operator-only splitter decision with ingestion-owned processing |
| Refines | [ADR-0004](0004-automatic-ingest.md) | Extends watcher completeness to CUE segment counts |
| Refines | [ADR-0085](0085-robust-release-year-discovery.md) | Adds JSON and directory/ancestor Artist/title/year completion beside the year fallback |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | Pipeline stages and source bounds remain the implementation frame |
| Related | [ADR-0060](0060-source-digest-exact-byte-reuse.md) | Segment-qualified source digests preserve exact-byte reuse across split tracks |
| Related | [ADR-0077](0077-extended-source-audio-formats.md) | Stored MP3 profile and accepted source formats remain authoritative |
| Related | [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Shared CUE image is excluded from per-track junk deletion |
| Related | [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | Drop resolution and consumption remain release-scoped |
| Evidence | `api/src/ingest/source.rs`, `api/src/media/mod.rs`, `api/src/ingest/pipeline.rs`, `api/src/job_handlers.rs` | Implementation |
| Evidence | `api/tests/media.rs`, `api/tests/ingest.rs`, source unit tests | Verification artifacts |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-16 | Proposed | Session (agent-authored) | Written from the owner's instruction that CUE processing and tag completion belong in ingestion, not a manual tool |
| 2026-12-16 | Accepted | Project owner | Owner instruction: "this should be part of the ingestion process - not a manual tool. I expect Melodee to scan in the incoming directory and process files to get ingested - this includes converting as necessary, setting any missing TAGS that it can parse from sidecar files (like sfv, json files, directory name, etc.)." |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Open follow-up: the operator splitter is removed;
if a legacy MP3 image with a single-file CUE must be split, it is currently
routed to review rather than re-encoded, which can be revisited with a separate
lossy-splitting decision.
