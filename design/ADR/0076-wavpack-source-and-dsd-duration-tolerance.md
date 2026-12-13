---
id: ADR-0076
title: "WavPack as an accepted lossless source and a truthful DSD duration check"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "media"
  - "source-formats"
summary: "WavPack (.wv) joins the accepted source formats and is normalized to the MP3 profile like FLAC/WAV/DSF, and DSD sources are verified against a duration window that matches real DSD-to-PCM behaviour."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-13 session: 'do all the options you present; proceed to implement converting .wv to mp3 like other media files'."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-13 session: 'do all the options you present; proceed to implement converting .wv to mp3 like other media files'."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0068
related_adrs:
  - ADR-0056
  - ADR-0068
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-13. Implemented and unit-verified (accepted-extension discovery, lossless lineage/tier, DSD duration window). Not yet released or deployed, so no production ingest of a real .wv release has been observed."
---

# ADR 0076 — WavPack as an accepted lossless source and a truthful DSD duration check

## 1. Context and problem statement

Operator investigation of `/incoming/complete` on the production installation on
2026-12-13 found two gaps in source-format acceptance.

1. **WavPack was silently invisible.** Accepted source audio was recognized by
   extension as `mp3`, `flac`, `m4a`, `ogg`, `opus`, `wav` and `dsf`
   ([source.rs](../../api/src/ingest/source.rs) `AUDIO_EXTENSIONS`). A release
   delivered only as `.wv` was therefore never a scan candidate: the watcher did
   not queue it, no review case was opened, and nothing appeared in the catalog or
   the review queue. Observed example: `ACDC – The Razors Edge-1990`, twelve
   `.wv` files, tracked state absent indefinitely.
2. **DSD normalization was rejected on real files.** [ADR-0068](0068-dsf-dsd-source-conversion.md)
   accepts DSF/DSD and states it is normalized to the MP3 profile. In practice a
   real DSD64 album (`Van Halen - 1984 {MFSL UDSACD 2248} [DSF]`) failed with
   `media.output_invalid` on every attempt. Reproduction showed the conversion
   itself is correct — output was `mp3`, 48 000 Hz, 320 kbps — but the reported
   duration moved by 1214 ms against a 750 ms tolerance
   (`DURATION_TOLERANCE_MS`), so a correct conversion was rejected as invalid.

Neither gap is a scanner or storage failure; both are decisions about which source
encodings the product accepts and how strictly a converted DSD stream is compared.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Lossless arrival replaces the stored asset after normalization | [ADR-0056](0056-auto-variant-conflict-resolution.md) | A lossless source must be classifiable as lossless, or it loses quality comparisons |
| Non-MP3 sources publish as MP3 320 kbps / 48 kHz | [ADR-0068](0068-dsf-dsd-source-conversion.md), `api/src/media/mod.rs` | WavPack must follow the same normalization path, no new stored format |
| Unsupported sources must not fail silently | [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) operator visibility, review queue | Silent skipping hid a whole release; the operator-facing docs must name the accepted set |
| DSD conversion is checked for truncation | `DURATION_TOLERANCE_MS` guard | The tolerance must not reject legitimate encoder/decoder offset |
| No new stored media format or schema change | [ADR-0007](0007-canonical-catalog.md), catalog `media_format` | Stored format stays `mp3`; only the accepted-source set changes |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep WavPack unsupported and document "convert first" | No code change | A whole release disappears with no queue entry; operator must pre-convert every drop | Rejected — the owner directed direct support |
| Add a `wv` value to the stored `media_format` enum | Explicit provenance | Schema/constraint change, new format for a file that is always published as MP3, and a second playback story | Rejected — unnecessary and constrains clients |
| Accept `.wv` and normalize to the existing MP3 profile | Reuses the FLAC/WAV/DSF path; no schema, storage or client change | Adds a decoder dependency already present in the image (ffmpeg `wavpack`) | **Selected** |
| Widen `DURATION_TOLERANCE_MS` globally | One-line change | Weakens the truncation guard for every format, including cheap MP3 re-encodes | Rejected |
| Per-source tolerance: wider only for DSD codecs | Keeps the strict window everywhere else; states why | One extra predicate and constant | **Selected** |
| Compare decoded PCM duration instead of container duration | Most precise | Requires a second full decode; large CPU cost on ingest | Rejected as disproportionate |

## 4. Decision

1. **WavPack is accepted source audio.** `wv` joins the accepted extension list
   that discovery, the automatic-ingest watcher and the drop janitor share. A
   `.wv` file is described, decoded, and normalized exactly like FLAC or WAV: it
   is verified, converted to MP3 320 kbps CBR at 48 kHz, and published as the
   preferred asset. No stored media format, schema, contract or client changes.
2. **WavPack is classified as lossless.** The `wavpack` probe codec yields
   `verified_lossless` lineage and the lossless quality tier, so an incoming
   WavPack release ties an already-normalized lossless asset and replaces a lossy
   one under the existing ADR-0056/0059 rules. The extension token `wv` and the
   `.wv` spelling are both recognized.
3. **The duration check is truthful for DSD.** The DSD-to-PCM filter and MP3
   encoder padding legitimately move the reported duration, so DSD sources
   (`dsd_lsbf`, `dsd_msbf`, both planar variants) are verified against
   `DSD_DURATION_TOLERANCE_MS` = 3000 ms. Every other source keeps the 750 ms
   window, so truncated output is still rejected.
4. **Out of scope.** `.ape`, `.tta`, `.wma`, audiobook containers and video
   remain unsupported and are still skipped; this record does not add review-queue
   reporting for unsupported extensions (see section 14).

## 5. Rationale

WavPack is a lossless codec whose real-world use mirrors FLAC: archival rips and
high-resolution transfers, including DSD-sourced material that was transcoded to
WavPack. The production example is instructive — the ACDC files probe as
`sample_rate=384000` WavPack, i.e. a DSD-derived transfer. Accepting them costs one
string in an existing list and reuses the conversion path that already exists, so
the marginal architectural surface is essentially zero while the operator-visible
outcome is a whole release becoming catalogable.

The measured DSD behaviour justifies a narrow, documented tolerance rather than a
global one. Reproducing the exact normalization on a real DSD64 track produced
`mp3 / 48000 Hz / 320 kbps` with a 1214 ms duration delta over 242 s (about 0.5%).
That is decoder filter and encoder padding, not lost audio, and it is an order of
magnitude below what a truncated conversion would show. The strict 750 ms window
stays for every other format so the guard keeps its original strength.

The owner selected both directions directly on 2026-12-13; the analysis above
explains the implementation but is not the origin of the decision.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0076-C01 | Discovery, the automatic-ingest watcher and the drop janitor MUST treat `wv` as accepted release audio, using the single shared extension list. | V01 |
| ADR-0076-C02 | A `.wv` source MUST be normalized to the stored profile (MP3, 320 kbps, 48 000 Hz) and published as a normal media asset; no new stored `media_format` value may be introduced. | V02 |
| ADR-0076-C03 | The `wavpack` probe codec MUST classify as `verified_lossless` lineage and as the lossless quality tier, alongside the `wv` extension spelling. | V03 |
| ADR-0076-C04 | DSD sources MUST be verified with the wider duration window; every other source MUST keep the strict window. | V04 |
| ADR-0076-C05 | A source format outside the accepted list MUST NOT be silently misclassified as ingestible; operator documentation MUST state the accepted set. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- `.wv`-only releases are discovered, ingested and catalogued instead of
  disappearing silently.
- Real DSD albums convert successfully, so the ADR-0068 promise holds.
- Quality comparison treats WavPack correctly, so it upgrades lossy incumbents and
  ties other lossless sources rather than scoring as unknown.

### Negative consequences and risks

- Ingest CPU rises for WavPack drops (WavPack decoding plus MP3 encode).
- High-resolution WavPack (for example 384 kHz) is downsampled to 48 kHz like
  every other accepted source; the original bytes are not retained.
- The wider DSD window tolerates up to 3 s of drift. A genuinely truncated DSD
  conversion shorter than 3 s would pass; this is accepted because the source
  asset remains on the drop until consumption and the duration drift observed on
  real material is ~1.2 s.

### Compatibility and product behavior

No API contract, schema or client change. The stored asset remains MP3, so
playback and streaming behaviour are unchanged. Operator-visible behaviour
changes: `.wv` drops now ingest, and DSF drops that previously failed now succeed.

## 8. Security, privacy and data integrity

No trust-boundary change. `.wv` is processed by the same bounded decode, profile
verification, content-digest publication and storage-boundary path as every other
accepted source; symlink, depth and sidecar bounds still apply. Accepting another
extension extends the set of bytes fed to `ffmpeg`, which is already treated as
untrusted input with a bounded, cancellable subprocess.

## 9. Performance, memory and operational implications

WavPack decoding is comparable to FLAC decoding; the dominant cost remains the
MP3 encode. The DSD tolerance change removes a failure loop (three retries per
album) that previously burned CPU to always fail. No memory or storage growth
beyond the existing per-track normalization.

## 10. Implementation, migration and recovery

- `AUDIO_EXTENSIONS` gains `wv`, which is the single list consumed by
  `auto_ingest_audio_extensions()` and the janitor.
- `quality_lineage` maps the `wavpack` codec to `verified_lossless`; `quality_tier`
  recognizes `wv` and `wavpack`.
- `media` owns `is_dsd_codec`, `DSD_DURATION_TOLERANCE_MS` and
  `duration_tolerance_ms(source_facts)`, and the normalization check calls it.
- No migration: existing rows are unaffected, and a previously failing directory
  is picked up the next time its content signature changes or its scan state is
  cleared by an operator.
- Recovery is the ordinary ingest path: a rejection still records a review case or
  a job reason and the source directory is not consumed.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0076-C01 | `ingest::source::tests::discovery_probes_each_audio_file_once_and_reuses_tags_for_the_release` (a `.wv` fixture beside `.mp3`/`.dsf`) | `.wv` discovered as release audio; one probe per file | Passed |
| V02 | ADR-0076-C02 | Manual reproduction against the deployed image: `ffmpeg -i X.wv -map 0:a:0 -c:a libmp3lame -b:a 320k -ar 48000` on a real 384 kHz WavPack file | Output `mp3`, 48 000 Hz, 320 kbps, duration delta 32 ms | Passed |
| V03 | ADR-0076-C03 | `ingest::pipeline::quality_comparison_tests::wavpack_source_is_lossless_and_ties_other_lossless_sources` | Lossless tier (2, 320, 48 000), `verified_lossless` lineage, ties a normalized lossless incumbent | Passed |
| V04 | ADR-0076-C04 | `media::tests::dsd_sources_get_the_wider_duration_window` | DSD codecs get 3000 ms; `flac`/`mp3`/`wavpack`/`pcm_s16le` keep 750 ms | Passed |
| V05 | ADR-0076-C05 | `docs/operations.md` accepted-source paragraph reviewed against `AUDIO_EXTENSIONS` | Both name the same set | Passed |

Remaining gap: no production ingest of a real `.wv` release has been observed
because this change is not yet released or deployed. End-to-end confirmation
belongs to the next release qualification.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0068](0068-dsf-dsd-source-conversion.md) | Extends the accepted lossless source set and makes the DSD duration check match real conversion behaviour; ADR-0068's DSF decision is unchanged |
| Related | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Defines the quality tier the WavPack lineage feeds |
| Related | [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Same-slot replacement rules applied to a WavPack arrival |
| Requirement | [docs/operations.md](../../docs/operations.md) | Operator-facing accepted-source documentation updated in the same change |
| Evidence | `api/src/ingest/source.rs`, `api/src/ingest/pipeline.rs`, `api/src/media/mod.rs` | Implementation and its unit tests |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Release session (agent-authored) | Drafted after investigating `/incoming/complete` on the production installation |
| 2026-12-13 | Accepted | Project owner | Owner instruction in the 2026-12-13 session: "do all the options you present; proceed to implement converting .wv to mp3 like other media files" |

The owner selected the direction directly; the agent transcribed the instruction
and supplied the supporting analysis.

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction.

Open follow-up (not decided here): an unsupported source extension is still
skipped without a review-queue entry, which is why the `.wv` gap went unnoticed for
so long. Whether silently-skipped formats should open an operator-visible review
case is left to a future decision; this record only names the accepted set in the
documentation.
