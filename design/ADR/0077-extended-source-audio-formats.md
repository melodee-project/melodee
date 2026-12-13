---
id: ADR-0077
title: "Extended source audio acceptance and standard MP3 conversion"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - media
  - source-formats
  - quality
summary: "Accept aac, aiff/aif/aifc, alac, ape, dff, m4b, mka, oga and wma beside the existing sources, normalize every accepted non-MP3 source to the MP3 320 kbps/48 kHz profile, classify lossless/lossy lineage correctly, bound long-form conversion, and keep VOB/video out; WavPack (ADR-0076) is verified, not re-implemented."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instructions in the 2026-12-13 session: ensure Melodee can convert aac, aiff, alac, ape, dff, dsf, flac, m4a, m4b, mka, mp3, oga, ogg, opus, wav, wma and wv to the standard MP3 format; the owner then corrected the list to exclude MP3 and directed that VOB/video containers are not converted, that WavPack is verify-only because another agent completed it, and that the work is performed on branch sph.2026-12-13.04."
status_authority: "Project owner"
status_reference: "Same owner instructions as decision_reference; the owner approved the implementation plan that contains this decision."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0079
refines:
  - ADR-0068
  - ADR-0076
related_adrs:
  - ADR-0004
  - ADR-0008
  - ADR-0009
  - ADR-0013
  - ADR-0016
  - ADR-0018
  - ADR-0050
  - ADR-0056
  - ADR-0059
  - ADR-0067
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-13 and implemented on branch sph.2026-12-13.04. Automated verification covers discovery, media conversion, quality classification, timeout scaling, multichannel downmix and the audio/video disjointness guard. APE, DST-compressed DFF, WMA Lossless and long-form M4B have the synthetic/manual qualification limits recorded in section 11; WavPack verification uses the existing ADR-0076 tests and does not claim new WavPack implementation."
---

# ADR 0077 — Extended source audio acceptance and standard MP3 conversion

## 1. Context and problem statement

Melodee already has a format-agnostic media path: discovery recognizes a closed
extension list, `ffprobe` establishes facts and a bounded full decode, the policy
preserves an existing valid MP3, and every other verified source is normalized to
MP3 320 kbps CBR at 48 kHz before publication
([ADR-0009](0009-storage-and-ingestion.md), `api/design/DECISIONS.md` D17,
[`api/src/media/mod.rs`](../../api/src/media/mod.rs)). The converter itself is
not MP3-lossless-specific; the gaps are in the enumerated discovery list, codec
classification and resource bounds.

At the start of this work the shared list in
[`api/src/ingest/source.rs`](../../api/src/ingest/source.rs) accepted `mp3`,
`flac`, `m4a`, `ogg`, `opus`, `wav`, `dsf` and `wv`. A release delivered as
`.aac`, `.aiff`, `.alac`, `.ape`, `.dff`, `.m4b`, `.mka`, `.oga` or `.wma` was
therefore not a release candidate at all: the watcher did not queue it, the
janitor classified it as unknown residue, and no conversion was attempted.
Several codecs were also misclassified for preferred-audio comparison: ALAC was
tier 2 but recorded `verified_encoded` lineage, APE was tier 2 but recorded
`unknown`, and uncompressed AIFF/PCM and WMA Lossless were not represented.

The owner directed on 2026-12-13 that Melodee convert all requested source
formats to the standard MP3 profile, then corrected the list to exclude MP3
itself (it is preserved, not converted), directed that VOB/video containers are
not converted, and clarified that WavPack was already completed by another
coding agent (ADR-0076) and must be verified rather than re-implemented.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Requested formats must be accepted and converted to standard MP3 | Owner instruction 2026-12-13 | Add the missing extensions to the single shared list; reuse the existing converter |
| MP3 is the target, not a conversion source | Owner correction 2026-12-13; DECISIONS D17 | Keep MP3 preservation; do not re-encode existing MP3 |
| VOB/video must not be converted | Owner instruction 2026-12-13; [ADR-0050](0050-inbound-video-handling.md) | No video extension enters the audio list; existing video policy unchanged |
| WavPack is already implemented | Owner instruction 2026-12-13; [ADR-0076](0076-wavpack-source-and-dsd-duration-tolerance.md) | Verify existing behavior and tests; do not change WavPack code |
| No stored format or contract change | [ADR-0008](0008-headless-services-and-storage-boundary.md), [ADR-0016](0016-ecosystem-versioning.md) | Published assets remain MP3; no migration or OpenAPI edit |
| Verified inspection, not header-only probing | [ADR-0009](0009-storage-and-ingestion.md), [ADR-0018](0018-ingestion-pipeline-as-built.md) | Every new source still passes `ffprobe` plus a bounded full decode |
| Quality comparison must stay honest | [ADR-0013](0013-quality-assessment.md), [ADR-0056](0056-auto-variant-conflict-resolution.md), [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Classify lossless/lossy lineage correctly so repeated lossless imports tie |
| Drop janitor and watcher must share the accepted set | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md), ADR-0018 C09 | One exported extension list; no second classification table |
| Long-form audio must remain bounded | Existing subprocess bounds; M4B/MKA use case | Scale decode/normalize bounds with duration and keep hard caps |
| DSF/DSD behavior already accepted | [ADR-0068](0068-dsf-dsd-source-conversion.md), ADR-0076 | Extend DSD handling to DSDIFF/DST without changing DSF behavior |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add the requested extensions and reuse the existing converter | Smallest surface; one verification standard; no schema, contract or storage change; reaches manual ingest, watcher and janitor automatically | More decoders are exposed to untrusted input; long-form and multichannel edge cases need explicit bounds | Selected |
| Keep the formats unsupported and require pre-conversion | No code change | Whole releases remain invisible; contradicts the owner instruction; operator must convert every drop | Rejected |
| Add a per-format conversion pipeline or store each source format | Explicit provenance for every format | New stored formats, schema/contract changes, second playback story and lossless storage growth; contradicts D17 | Rejected |
| Add VOB/video to the audio list because FFmpeg can decode it | One list for all FFmpeg inputs | Video is not music; conflates audio and video policy; contradicts ADR-0050 and the owner instruction | Rejected |
| Re-implement WavPack as part of this change | Uniformity of the diff | Duplicates already-accepted ADR-0076 work; risks conflicting with the other agent's committed implementation | Rejected — verify only |

## 4. Decision

The following is authorized:

1. The shared accepted-source extension list becomes `aac`, `aif`, `aifc`,
   `aiff`, `alac`, `ape`, `dff`, `dsf`, `flac`, `m4a`, `mka`, `mp3`,
   `oga`, `ogg`, `opus`, `wav`, `wma` and `wv`. `.aif`/`.aifc` are the standard
   AIFF/AIFF-C aliases. The existing `wv` entry and all existing entries are
   retained. **Amended by [ADR-0079](0079-spoken-word-exclusion.md):** `m4b` was
   in this list and has been removed, because M4B is the audiobook container and
   spoken-word content is excluded from the music catalog.
2. Every accepted non-MP3 source uses the existing inspection and normalization
   path: `ffprobe` facts, a bounded full decode, `libmp3lame` at 320 kbps CBR /
   48 kHz, output re-inspection and duration verification. No per-format
   converter and no second stored profile are introduced.
3. DFF/DSDIFF is accepted. Uncompressed DSDIFF (`dsd_msbf`) and DST-compressed
   DSDIFF (`dst`) are treated as DSD for lineage and for the wider duration
   window, exactly as DSF is treated by ADR-0068/0076.
4. Quality lineage and tier are corrected for the new sources: FLAC, ALAC, APE,
   WavPack, WMA Lossless, TTA, DSD/DST and uncompressed PCM are
   `verified_lossless`/tier 2; MP3, AAC, Vorbis, Opus, WMA v1/v2/Pro and
   companded PCM (µ-law/A-law) are `verified_encoded`/tier 1; unknown codecs
   remain unknown but still convert. WavPack's existing mapping is preserved.
5. WMA Voice (`wmavoice`) is not a music source. A probed `wmavoice` file is
   rejected/fails closed rather than entering the music conversion path. WMA
   v1/v2/Pro remain accepted.
6. More than two source channels are downmixed to stereo for the MP3 output;
   mono and stereo sources keep their channel layout.
7. Decode and normalize subprocess timeouts scale with the probed source
   duration and are hard-capped: decode `120 s + 60 s per started hour`, cap
   `1800 s`; normalize `300 s + 120 s per started hour`, cap `3600 s`.
8. No database migration, `media_asset.media_format` value, OpenAPI change, API
   operation or client change is introduced. The published asset remains MP3.
9. VOB and all video containers are excluded. No video extension is added to
   the shared audio list, and the audio/video extension sets must remain
   disjoint.
10. WavPack (ADR-0076) is verify-only in this change. Its existing extension,
    lossless classification and tests are retained unchanged.

## 5. Rationale

The accepted media policy already says every accepted non-MP3 source is
normalized to MP3 320 kbps CBR / 48 kHz. Nothing in that policy is specific to
FLAC or WAV. The actual obstacle was an enumerated discovery list and a small
number of codec-classification gaps. Extending the one shared list restores the
intended behavior with the least new surface: one code path, one verification
standard, one stored profile, and no schema or contract risk. The same list
already drives the automatic-ingest watcher, the audio count and the drop
janitor, so one change reaches all consumers.

Correct classification matters independently of conversion. The stored asset is
MP3, so the recorded source lineage is what tells preferred-audio comparison
whether a later import is an equivalent lossless source. Recording ALAC or APE
as encoded/unknown would make a repeated lossless import look like an upgrade
and could loop replacements; recording uncompressed PCM as unknown would fail to
upgrade a lossy incumbent. The classification fix is therefore a stability and
evidence correction, not a new scoring policy.

DFF is the container left open by ADR-0068. FFmpeg's `iff` demuxer already
decodes uncompressed DSDIFF and DST frames, and the installed image contains
those decoders, so accepting `.dff` is the same kind of extension as ADR-0068's
DSF support. The DSD duration window already exists from ADR-0076; DST joins the
same window.

Long-form M4B/MKA material makes the existing fixed 300 s normalize bound
untruthful for legitimate audiobooks. Scaling with probed duration and keeping a
hard cap preserves the resource bound while allowing long books to complete.
VOB/video exclusion is explicit because FFmpeg can decode video but Melodee's
video policy is separate and a video-only drop must never become an audio
release candidate.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0077-C01 | Discovery, the automatic-ingest watcher, the audio-count check and the drop janitor MUST use the single shared audio extension list, which MUST include all requested formats and MUST remain lowercase, sorted and duplicate-free. | V01, V08 |
| ADR-0077-C02 | Every accepted non-MP3 source MUST pass `ffprobe` inspection and a bounded full decode before conversion; a file that cannot be probed or decoded MUST fail closed with no publication and no source deletion. | V02, V07 |
| ADR-0077-C03 | A converted source MUST be published as MP3 at 320 kbps CBR / 48 kHz, the output MUST be independently re-inspected, and the duration MUST match within the accepted tolerance. | V02, V03 |
| ADR-0077-C04 | DFF MUST be accepted; uncompressed DSDIFF and DST-compressed DSDIFF MUST classify as DSD and use the 3000 ms duration window. | V02, V06 |
| ADR-0077-C05 | Lossless sources MUST record `verified_lossless` and tier 2; lossy sources MUST record `verified_encoded` and tier 1; companded PCM MUST NOT be classified lossless; WavPack's existing mapping MUST be preserved. | V05 |
| ADR-0077-C06 | Decode and normalize subprocesses MUST use duration-scaled timeouts with hard caps; no unbounded subprocess may be introduced. | V06 |
| ADR-0077-C07 | A source with more than two channels MUST produce a valid stereo MP3; mono/stereo sources MUST keep their channel layout. | V03 |
| ADR-0077-C08 | No schema, `media_format`, OpenAPI, API-operation or client change may be introduced; the published asset MUST remain MP3. | V11 |
| ADR-0077-C09 | No VOB/video extension may enter the audio list; the audio and video extension sets MUST be disjoint and video handling MUST remain unchanged. | V08, V09 |
| ADR-0077-C10 | WavPack MUST remain exactly as accepted by ADR-0076; this change MUST verify it and MUST NOT rewrite its extension, mapping, fixture or tests. | V00 |

## 7. Consequences and trade-offs

### Positive consequences

- Releases delivered as AAC, AIFF, ALAC, APE, DFF, M4B, MKA, OGA or WMA become
  discoverable, convertible and catalogable instead of silently skipped.
- Every requested format shares one verified MP3 conversion path, so behavior is
  consistent and the stored catalog remains MP3-only.
- Preferred-audio comparison records the correct lineage for lossless and lossy
  sources, avoiding false upgrade loops.
- Long audiobooks can complete under bounded, duration-scaled subprocess limits.
- VOB/video remains outside the audio path and cannot be accidentally accepted.
- WavPack keeps the completed ADR-0076 behavior without conflicting work.

### Negative consequences and risks

- The API feeds more container/codec combinations to FFmpeg; all remain
  untrusted input under the same bounded subprocess, caps and cancellation
  predicates. This is an extension of the existing surface, not a new trust
  boundary.
- Long-form caps can still reject an extremely long or very slow conversion; the
  failure is fail-closed with the existing stable reason code. The caps are
  policy values and may be tuned only through a reviewed change.
- M4B/MKA chapters and multiple audio streams are not preserved; the first audio
  stream is converted as one track.
- DSF/DFF/WMA Lossless/APE decoding is CPU-heavier than PCM; the dominant cost
  is still the MP3 encode.
- APE and DST-compressed DFF lack deterministic synthetic end-to-end fixtures in
  the shipped FFmpeg (no APE encoder, no DST muxer); those cases retain a manual
  qualification gap.
- Existing database rows with the old lineage are not migrated; only new
  ingests get the corrected classification.

### Compatibility and product behavior

No API contract, schema, stored format, client or playback behavior changes.
Published assets remain MP3 and are served exactly as before. Operator-visible
behavior changes: the added extensions are now accepted, DFF/DST converts,
multichannel sources become stereo MP3, and long-form conversion can complete.
VOB/video behavior is unchanged. WavPack behavior is unchanged and verified.

## 8. Security, privacy and data integrity

No trust-boundary change. Every new source remains untrusted input handled by the
same bounded scan, no-symlink/path-containment guards, `ffprobe`/`ffmpeg`
subprocess timeouts, output caps, verified descriptor probing, output
re-inspection and storage-boundary publication. The converter only reads the
source and writes a new MP3; it never mutates the source. A malformed or
DRM-protected file cannot delete source data: the watcher consumption and
janitor fail-closed rules are untouched. The WMA Voice exclusion fails closed
before publication. No credentials, listener data or private metadata handling
changes. No binary data is stored in PostgreSQL.

## 9. Performance, memory and operational implications

The extension check is constant-time. Decoding AAC/AIFF/ALAC/APE/DFF/MKA/WMA costs
more CPU than copying a preserved MP3, and lossless/high-resolution sources are
downsampled to the stored profile. The dominant cost remains the MP3 encode.
Duration-scaled timeouts increase the maximum wall time a worker may spend on a
legitimate long source (up to 1800 s decode / 3600 s normalize), but the hard caps
and existing per-job concurrency/resource limits still bound the system. Short
tracks keep the previous tight bounds. No throughput or latency guarantee is
claimed; long-form timing is a qualification item.

## 10. Implementation, migration and recovery

- `api/src/ingest/source.rs`: expand the shared extension list; keep the single
  accessor; add discovery and list-shape tests.
- `api/src/media/mod.rs`: recognize `dst` as DSD; add duration-scaled decode and
  normalize timeouts with caps; downmix `>2` channels to stereo; reject
  `wmavoice`; add unit tests.
- `api/src/ingest/pipeline.rs`: correct/extend lossless/lossy lineage and tier
  classification for the new sources while preserving WavPack; add tests.
- `api/tests/media.rs`: synthetic fixtures and conversion tests for AAC, AIFF,
  ALAC, M4B, MKA, OGA, WMA and DFF, plus a 6-channel downmix test.
- `api/tests/ingest.rs`: end-to-end AIFF ingest proving discovery, conversion,
  lossless lineage and published MP3.
- `api/src/job_handlers.rs` / `api/src/ingest/janitor.rs`: watcher/janitor
  classification tests and the audio/video disjointness guard.
- `scripts/backfill_source_observations.py`: align the historical audio count
  with the accepted list (no video extensions).
- `docs/operations.md`: accepted-source and conversion statement, including the
  VOB/video exclusion and M4B/MKA limits.
- Changelogs, `api/MANIFEST.sha256` entries for changed baseline documents, and
  implementation evidence/status.

There is no database migration. Publication, exact-byte reuse, fencing, retries
and recovery are the existing pipeline paths. Rollback is removal of the added
extensions (and the timeout/downmix/WMA Voice guard if needed); already-published
MP3s remain valid and no source encoding is ever stored. WavPack is untouched by
the rollback.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V00 | ADR-0077-C10 | Existing `ingest::source` discovery (`.wv`), `wavpack_source_is_lossless_and_ties_other_lossless_sources` and `dsd_sources_get_the_wider_duration_window` | Pass unchanged; no WavPack diff | Passed before implementation |
| V01 | C01 | Source discovery test with every accepted extension and an uppercase extension; list-shape test | All discovered; one probe each; lowercase/sorted/unique | Passed |
| V02 | C02, C03, C04 | `cargo test --locked --test media` conversion table plus DFF fixture | Each source normalizes to MP3 320/48k; DFF is `iff`/`dsd_msbf`; object published | Passed |
| V03 | C03, C07 | Six-channel MKA media test | Output MP3 has two channels and the standard profile | Passed |
| V04 | C02, C03 | `api/tests/ingest.rs` AIFF end-to-end | Stored MP3, `verified_lossless` lineage, 320/48k, distinct source digest, object exists | Passed |
| V05 | C05 | `quality_comparison_tests` for ALAC, APE, AIFF PCM, companded PCM, WMA Lossless/lossy and DST | Correct lineage/tier; lossless ties; existing WavPack test unchanged | Passed |
| V06 | C04, C06 | Media unit tests for DST and timeout formulas | DST gets 3000 ms; timeout base/scale/cap values correct | Passed |
| V07 | C02 | Malformed/truncated input tests; WMA Voice plan test | Fail closed with stable reason; no publication/deletion | Passed |
| V08 | C01, C09 | Watcher audio-count and janitor classification tests; `vob` remains video | New extensions are audio; VOB is video | Passed |
| V09 | C09 | Audio/video extension disjointness test | No `vob`/`mkv`/`mp4`/video extension in audio list | Passed |
| V10 | C01 | Review `docs/operations.md`, backfill tuple and `AUDIO_EXTENSIONS` | All name the same audio set and exclude VOB/video | Passed |
| V11 | C08 | `python3 scripts/do-prechecks.py` / `make check`, `python3 scripts/adr.py check`, `make contracts-check`, `make versions` | API gate PASS; contracts/versions clean. Aggregate `make check` is blocked only by the Admin UI Node engine mismatch (host Node 24 vs `>=22.23.1 <23`), not this change | API PASS; aggregate environment-blocked |

Test gaps and outstanding qualification: APE end-to-end (planning reproduced a
public 60.48 s APE sample converted to MP3 320/48k; no deterministic automated
fixture without an APE encoder), DST-compressed DFF (no DST muxer; manual
sample required), WMA Lossless (no deterministic encoder fixture), and long-form
M4B timing against the caps. These are synthetic-fixture limitations, not known
defects. WavPack is not a new implementation and is covered by its existing
ADR-0076 evidence.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0068](0068-dsf-dsd-source-conversion.md) | Extends accepted source audio and DSD handling to DSDIFF/DST; DSF behavior is unchanged |
| Refines | [ADR-0076](0076-wavpack-source-and-dsd-duration-tolerance.md) | Extends the accepted source set and preserves the DSD duration window; WavPack remains accepted and is verified, not re-implemented |
| Related | [ADR-0009](0009-storage-and-ingestion.md), DECISIONS D17 | Applies the accepted normalize-non-MP3 storage policy to the new sources |
| Related | [ADR-0013](0013-quality-assessment.md), [ADR-0056](0056-auto-variant-conflict-resolution.md), [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Lossless/lossy lineage feeds preferred-audio comparison and the incumbent tie rule |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) C09 | As-built source enumeration extended by this record |
| Related | [ADR-0004](0004-automatic-ingest.md), [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Watcher and janitor consume the same shared list |
| Related | [ADR-0050](0050-inbound-video-handling.md) | Video policy remains separate; VOB/video is explicitly excluded from audio acceptance |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md), [ADR-0016](0016-ecosystem-versioning.md) | No stored format, migration or contract change |
| Evidence | [`api/src/ingest/source.rs`](../../api/src/ingest/source.rs), [`api/src/media/mod.rs`](../../api/src/media/mod.rs), [`api/src/ingest/pipeline.rs`](../../api/src/ingest/pipeline.rs) | Implementation |
| Evidence | [`api/tests/media.rs`](../../api/tests/media.rs), [`api/tests/ingest.rs`](../../api/tests/ingest.rs), [`api/src/job_handlers.rs`](../../api/src/job_handlers.rs), [`api/src/ingest/janitor.rs`](../../api/src/ingest/janitor.rs) | Conversion, end-to-end, watcher and janitor coverage |
| Evidence | [`docs/operations.md`](../../docs/operations.md), [`scripts/backfill_source_observations.py`](../../scripts/backfill_source_observations.py) | Operator-facing accepted set and historical count alignment |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Implementation session (agent-authored) | Drafted after investigating the existing converter, source list and ADR-0068/0076 |
| 2026-12-13 | Accepted | Project owner | Owner instructions in this session: convert the requested formats to standard MP3; exclude MP3 as a source; do not convert VOB/video; treat WavPack as verify-only; work on `sph.2026-12-13.04`. The owner then approved the implementation plan containing this decision. |

The owner selected the direction directly. The agent transcribed the instruction
and supplied the supporting analysis; acceptance does not claim production
qualification or that every manual sample has been exercised.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It records an owner-directed decision and
its implementation on `sph.2026-12-13.04`.

Outstanding follow-ups, not blockers to this record:

- Decide whether an unsupported source extension should open an operator-visible
  review case (the open follow-up already noted by ADR-0076). This record does not
  add review-queue reporting for skipped extensions.
- Tune the long-form timeout caps only through a reviewed change if real
  audiobook measurements show the initial policy is wrong.
- Qualify APE, DST-compressed DFF, WMA Lossless and long-form M4B against real
  samples; do not treat the synthetic/manual gaps as proof of production
  readiness.
- A future decision may add chapter preservation for M4B or native DSD playback;
  neither is in scope here.
