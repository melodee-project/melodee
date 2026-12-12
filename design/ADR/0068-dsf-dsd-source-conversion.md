---
id: ADR-0068
title: "DSF (DSD) source support for ingestion conversion"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - media
  - quality
summary: "Direct Stream Digital sources in a DSF container are accepted as release audio, verified by the normal probe/decode path, normalized to the accepted MP3 320 kbps/48 kHz storage profile and classified as verified lossless for quality comparison."
date_recorded: "2026-12-11"
date_proposed: "2026-12-11"
date_accepted: "2026-12-11"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-11 session: \"Ensure that Melodee can convert dsf and wav files as it does flac and wav\"."
status_authority: "Project owner"
status_reference: "Same instruction as decision_reference: the owner directed that DSF sources be converted like FLAC/WAV, which is the capability this record authorizes."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0009
related_adrs:
  - ADR-0004
  - ADR-0009
  - ADR-0013
  - ADR-0018
  - ADR-0050
  - ADR-0059
legacy_ids: []
qualification: "Accepted 2026-12-11. Implementation and targeted automated verification use synthetic DSF fixtures and the installed FFmpeg; no real SACD-rip corpus, real library or production qualification is claimed. DSD-specific listening qualification and performance measurement on very large DSF files remain outstanding."
---

# ADR 0068 — DSF (DSD) source support for ingestion conversion

## 1. Context and problem statement

SACD rips and other Direct Stream Digital (DSD) sources commonly arrive as a
DSF container (`.dsf`). `FFmpeg`/`ffprobe` decode DSF natively, reporting a DSD
codec (`dsd_lsbf_planar` for ordinary DSF, and `dsd_msbf_planar`,
`dsd_lsbf`, `dsd_msbf` for other bit orders/layouts) and a PCM-equivalent
sample rate (for example `352800` for DSD64, the rate after the DSD decimation
filter). The existing normalization path is format-agnostic: it verifies a
non-MP3 source with `ffprobe` plus a bounded decode and normalizes it to MP3
320 kbps CBR at 48 kHz ([ADR-0009](0009-storage-and-ingestion.md),
`api/design/DECISIONS.md` D17). Nothing in the converter itself blocks DSF.

Discovery does block it. The bounded source scan in
`api/src/ingest/source.rs` accepts a closed audio-extension list (`mp3`,
`flac`, `m4a`, `ogg`, `opus`, `wav`), recorded in
[ADR-0018](0018-ingestion-pipeline-as-built.md) C09. The automatic-ingest
watcher and the drop janitor reuse that list. A dropped release containing
`.dsf` tracks is therefore not a release candidate at all: it is never
enqueued, its audio is never converted, and the janitor treats the DSF files as
unknown residue rather than release audio. The quality classifier has the
matching gap: DSD codecs are not in the lossless tier and would be recorded as
unknown lineage, so a DSF arrival would not compete as a lossless source.

The owner directed on 2026-12-11 that Melodee must convert DSF sources the same
way it already converts FLAC and WAV.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| DSF sources must be ingestible and converted | Owner instruction 2026-12-11 | Add `.dsf` to the source audio allowlist |
| Existing stored-audio policy must be preserved | [ADR-0009](0009-storage-and-ingestion.md), `api/design/DECISIONS.md` D17 | DSF is normalized to MP3 320 kbps CBR / 48 kHz; it is never stored as DSD |
| Existing MP3 preservation must not change | D17, ADR-0018 | The preserve path is untouched; only recognized non-MP3 sources change |
| Inspection must remain verified, not header-only | ADR-0009, ADR-0018 | DSF goes through the same `ffprobe` plus bounded decode verification |
| Quality and preferred-audio comparison must stay correct | [ADR-0013](0013-quality-assessment.md), [ADR-0056](0056-auto-variant-conflict-resolution.md), [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | DSD sources classify as verified lossless |
| Bounded source scan and fail-closed drop handling must be preserved | ADR-0018 C09, [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | The change extends classification only; bounds, receipt and deletion rules do not move |
| No schema or wire-contract change for a source format | [ADR-0008](0008-headless-services-and-storage-boundary.md), ADR-0016 | The published `media_asset.media_format` remains `mp3`; no migration or OpenAPI change |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add `dsf` to the source allowlist and classify DSD as lossless, reusing the existing converter | Smallest change; reuses verified probe/decode; no storage, schema or contract change; automatically reaches manual ingest, the watcher and the janitor | DSF still pays the DSD decode/decimation cost and loses bit depth in the published MP3 | Selected |
| Keep DSF unsupported | No new code | Does not meet the owner instruction; DSD drops are silently ignored or reported as unknown residue | Rejected |
| Convert DSF to FLAC and store lossless preferred audio | Preserves more source information | Changes the accepted stored-output policy (D17) and preferred-asset semantics for every format; would need a broader decision | Rejected for this ADR |
| Add a native DSD playback path or store the DSF object itself | No conversion loss for capable clients | Contradicts the single stored profile, expands client/streaming scope, and keeps very large DSD files | Rejected for this ADR; separate future decision if required |
| Recognize `.dsf` but leave DSD at the unknown quality tier | Minimal change | A lossless DSD arrival would compare as unknown, so it could not upgrade preferred audio and lineage evidence would be wrong | Rejected |

## 4. Decision

DSF is an accepted release-audio source. The decision authorizes:

1. `.dsf` is added to the bounded source audio-extension list
   (`api/src/ingest/source.rs`). The same exported list continues to drive the
   automatic-ingest watcher, the audio-file count used for consumption and the
   drop janitor's audio classification. No second extension list is introduced.
2. DSF follows the existing acquisition and verification path unchanged:
   `ffprobe` container/codec/duration facts plus a bounded full decode to the
   null muxer. A DSF that cannot be probed or decoded is rejected or routed to
   the existing failure/review behavior; it is never published and nothing is
   deleted because of it.
3. DSF is normalized through the existing `ffmpeg` profile to MP3 320 kbps CBR
   at 48 kHz, and the produced MP3 is independently inspected and verified
   before publication. DSF takes the normalize path; it is never preserved as
   an existing MP3 and never published as a DSD object.
4. DSD codecs (`dsd_lsbf`, `dsd_msbf`, `dsd_lsbf_planar`,
   `dsd_msbf_planar`) are classified in the lossless quality tier and recorded
   as `verified_lossless` lineage in `api/src/ingest/pipeline.rs`. The
   post-normalization canonical-profile comparison and the ADR-0056 incumbent
   tie rule are unchanged, so two lossless rips still tie and the incumbent is
   kept.
5. No database schema, `media_asset` format value, API operation, OpenAPI
   artifact or client behavior changes: the stored asset is MP3. The
   one-time legacy source-observation backfill script recognizes `.dsf` so its
   historical counts match live discovery.

The following are explicitly out of scope and unchanged: DSDIFF/DFF extension
support, native DSD playback, derived DSD caches, samplerate conversion policy
for DSD, and any deletion or retention rule.

## 5. Rationale

The accepted media policy already says "accepted non-MP3 audio is normalized to
MP3 320 kbps CBR at 48 kHz". Nothing in that policy is MP3-lossless-specific,
and the converter already handles any audio `FFmpeg` can probe and decode. The
actual obstacle was an enumerated discovery allowlist that predates DSF
support. Extending that one list restores the intended behavior with the least
new surface: one code path, one verification standard, one stored profile, and
no schema or contract risk.

DSF must be treated as lossless for comparison because its 1-bit encoding does
not discard musical information the way a lossy codec does. Without that,
re-importing the same recording as DSF would be recorded as unknown lineage and
could not take its correct place in the preferred-audio comparison established
by [ADR-0059](0059-same-slot-preferred-audio-upgrade.md). Comparing after the
canonical normalization profile keeps ADR-0056's stability rule: swapping a
FLAC copy for an equivalent DSD copy does not create an endless upgrade loop.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0068-C01 | The bounded source scan MUST discover `.dsf` as release audio, and the watcher, consumption count and drop janitor MUST share that same exported extension list. | V01, V04 |
| ADR-0068-C02 | A discovered DSF MUST pass the existing `ffprobe` inspection and bounded decode verification before any conversion or publication. | V02 |
| ADR-0068-C03 | A DSF source MUST be normalized to the accepted stored profile (MP3 320 kbps CBR at 48 kHz) and the output MUST be independently re-inspected; a DSF MUST NOT be preserved or published as DSD. | V02 |
| ADR-0068-C04 | DSD codecs MUST classify in the lossless quality tier and MUST be recorded as `verified_lossless` source lineage; the canonical lossless comparison and incumbent tie rule MUST be preserved. | V03 |
| ADR-0068-C05 | An unreadable, undecodable or otherwise invalid DSF MUST fail closed: no publication and no source deletion. | V02, V05 |
| ADR-0068-C06 | This change MUST NOT add a stored `dsf` media format, database migration, OpenAPI change or new API operation; published assets remain MP3. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- DSD drops and manual ingest requests now behave like FLAC/WAV: verified,
  converted and published as ordinary playable MP3.
- The watcher and janitor stop treating DSF as unknown residue, so processed
  DSD drops can be consumed normally and unprocessed ones are reported as audio.
- Quality lineage and preferred-asset comparison stay honest for lossless DSD
  arrivals.
- No schema, contract, client or stored-object change is required.

### Negative consequences and risks

- DSD decode and decimation cost more CPU than PCM/FLAC inspection, and a long
  DSD track can produce a large intermediate decode. The existing bounded
  inspect (120 s) and normalize (300 s) timeouts still apply; a very large
  DSD512/DSD1024 track could exceed them and fail closed. This is accepted for
  now and is recorded as a qualification item, not a silent success.
- The published MP3 discards the source's high-frequency DSD content. This is
  the same lossy-storage trade-off already accepted for every non-MP3 source.
- `ffprobe` duration facts for DSF can be container-derived; the existing
  bounded decode plus output duration check remain the authoritative guard.

### Compatibility and product behavior

This is an additive capability: existing MP3/FLAC/WAV/M4A/OGG/Opus behavior is
unchanged. Stored objects, database rows, API responses and clients see no new
format. It extends the accepted source-extension enumeration recorded in
[ADR-0018](0018-ingestion-pipeline-as-built.md) C09 for DSF only; ADR-0018
remains the as-built record for its period, following the same pattern by which
[ADR-0050](0050-inbound-video-handling.md) added video extensions without
rewriting that record.

## 8. Security, privacy and data integrity

DSF remains untrusted input. The bounded scan, no-symlink and path-containment
guards, `ffprobe`/`ffmpeg` subprocess timeouts and output caps, verified
descriptor probing, output re-inspection and duration tolerance all apply
unchanged. The conversion only reads the source and writes a new MP3 into
workspace/publication storage; it never mutates the source. A malformed DSF
cannot delete source data: the watcher consumption rule and the janitor's
fail-closed rules are untouched. No credentials, listener data or private
metadata handling changes.

## 9. Performance, memory and operational implications

The extension check is constant-time and adds no scan cost. DSF inspection and
normalization are heavier than PCM: DSD64 carries 5.6 Mbps and the decoder
decimates to PCM before MP3 encoding, scaling roughly with track length and
DSD rate. The existing 120 s inspect and 300 s normalize subprocess bounds,
per-job resource limits and cancellation predicate bound the work; a failure is
reported with the existing stable reason codes. No throughput or latency
measurement is claimed here; very large DSD files are a planned qualification
item.

## 10. Implementation, migration and recovery

- `api/src/ingest/source.rs`: add `.dsf` to `AUDIO_EXTENSIONS`; the exported
  accessor continues to serve the watcher, consumption count and janitor.
- `api/src/ingest/pipeline.rs`: classify the four DSD codec names as lossless
  (`quality_tier`) and `verified_lossless` (`quality_lineage`).
- `api/src/ingest/janitor.rs`: no code change; the shared list classifies DSF as
  audio.
- `api/tests/media.rs`: synthetic block-aligned DSF fixture plus an
  inspect/normalize/publish test.
- `api/tests/ingest.rs`: end-to-end ingest of a DSF release, asserting the
  stored MP3 profile, lossless lineage, recorded source digest and published
  object.
- `scripts/backfill_source_observations.py`: include `.dsf` in the historical
  audio count.
- `docs/operations.md`: list the accepted source extensions and the
  normalization behavior.

There is no database migration. Publication, exact-byte reuse, fencing,
retries and recovery are the existing pipeline paths. Rollback is the removal
of `.dsf` from the allowlist; already-published MP3s remain valid and no DSD
object is ever created.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0068-C01 | `cargo test --locked --lib -- ingest::source::tests::discovery_probes_each_audio_file_once_and_reuses_tags_for_the_release` | A `.dsf` file is discovered and probed as release audio | Passed 2026-12-11 |
| V02 | ADR-0068-C02, C03, C05 | `cargo test --locked --test media generated_dsf_is_inspected_normalized_verified_and_published` | Synthetic DSF probes as `dsf`/`dsd_lsbf_planar`, takes `Normalize`, produces the verified MP3 profile and publishes it | Passed 2026-12-11 |
| V03 | ADR-0068-C04 | `cargo test --locked --lib -- ingest::pipeline::quality_comparison_tests` | DSD compares as tier-2 lossless, ties a normalized lossless incumbent and records `verified_lossless` | Passed 2026-12-11 |
| V04 | ADR-0068-C01 | `cargo test --locked --lib -- ingest::janitor::tests::dsf_is_classified_as_release_audio` | DSF classifies as audio, not unknown residue | Passed 2026-12-11 |
| V05 | ADR-0068-C05, C06 | `python3 scripts/do-prechecks.py` full gate, plus diff review | No migration, OpenAPI or stored-format change; full gate passes against the final candidate | Required for completion; the literal verdict is recorded in the change report |
| V06 | ADR-0068-C03, C04 | `bash scripts/dev-db.sh run --test ingest dsf_source_is_normalized_published_and_recorded_as_lossless` | End-to-end ingest commits a Track whose preferred asset is stored `mp3` at 320 kbps/48 kHz with `verified_lossless` lineage, the DSF source digest and a published object | Passed 2026-12-11 |

Test gaps and outstanding qualification: real SACD-rip/DSF corpus, DSD128–DSD1024
material, very large DSF files against the subprocess timeouts, and DSD-to-MP3
listening quality. These are synthetic-fixture limitations, not known defects.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0009](0009-storage-and-ingestion.md) | Applies the accepted normalize-non-MP3 storage policy to DSF |
| Related | [ADR-0013](0013-quality-assessment.md) | Lossless lineage feeds the audio quality assessment |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md) | As-built source-scan record whose extension enumeration this decision extends for DSF |
| Related | [ADR-0004](0004-automatic-ingest.md) | Automatic ingestion discovers the newly accepted DSF audio |
| Related | [ADR-0050](0050-inbound-video-handling.md) | Precedent for adding inbound file extensions through a new accepted record |
| Related | [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Canonical lossless comparison and tie behavior apply to DSD |
| Evidence | `api/src/ingest/source.rs`, `api/src/ingest/pipeline.rs`, `api/src/ingest/janitor.rs` | Source scan, quality classification and drop classification |
| Evidence | `api/tests/media.rs`, `api/src/ingest/source.rs` tests, `api/src/ingest/pipeline.rs` tests, `api/src/ingest/janitor.rs` tests | Synthetic DSF fixture and regression coverage |
| Evidence | `docs/operations.md`, `scripts/backfill_source_observations.py` | User-facing format statement and legacy count alignment |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-11 | Proposed and accepted | Project owner | Owner instruction in the 2026-12-11 session: "Ensure that Melodee can convert dsf and wav files as it does flac and wav." The instruction selects the capability; the extension-list, lossless-tier and storage-profile mechanics are implementation within the already accepted ADR-0009/D17 policy. |

The owner instruction is the authorization for this precise capability. It does
not authorize native DSD playback, a lossless stored-output policy change,
DDF/DFF support, or any publication/release action.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records an owner-directed decision
and its implementation. Observed implementation facts at acceptance: DSF is
decoded by the installed native `FFmpeg` demuxer/decoder with no external
library; the fixture is a synthetic 87-block DSD64 stereo file because the
installed `FFmpeg` build has no DSF muxer; and the published asset is ordinary
MP3, so no stored format was added.

Outstanding follow-ups (not blockers to this record): measure large-DSD-file
normalization against the existing 300 s bound and tune the bound only through a
reviewed decision if needed; qualify a real SACD-rip corpus; decide separately
whether DSDIFF/DFF sources should also be accepted.
