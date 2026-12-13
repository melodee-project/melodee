# Source-format coverage — ADR-0077

**Date:** 2026-12-13  
**Branch:** `sph.2026-12-13.04`  
**Base:** `eff9562` (even with `main` when the work started)  
**Governing decision:** [ADR-0077](../../../../design/ADR/0077-extended-source-audio-formats.md)

## Scope

Extend the shared accepted-source list to `aac`, `aif`/`aifc`/`aiff`, `alac`,
`ape`, `dff`, `m4b`, `mka`, `oga` and `wma`, and convert every accepted non-MP3
source to the existing MP3 320 kbps CBR / 48 kHz profile. The change also:

- treats DSDIFF and DST (`dst`) as DSD for lineage and the 3000 ms duration
  window;
- corrects lossless/lossy lineage for ALAC, APE, uncompressed AIFF/PCM and WMA
  Lossless;
- downmixes more than two channels to stereo;
- rejects WMA Voice as non-music content;
- scales decode/normalize subprocess bounds by probed duration under hard caps;
- keeps VOB/video out of the audio list and tests that the audio/video extension
  sets are disjoint.

WavPack (ADR-0076) is **verify-only**. No WavPack source, mapping, fixture or
test was modified.

## WavPack baseline verification (before the new work)

Commands (from `api/`):

```sh
cargo test --locked --lib ingest::source::tests::discovery_probes_each_audio_file_once_and_reuses_tags_for_the_release
cargo test --locked --lib ingest::pipeline::quality_comparison_tests::wavpack_source_is_lossless_and_ties_other_lossless_sources
cargo test --locked --lib media::tests::dsd_sources_get_the_wider_duration_window
```

Result: all three passed (1/1 each) against the unmodified tree.

## Automated verification performed

| Check | Command | Result |
|---|---|---|
| Source discovery, list shape, all extensions | `cargo test --locked --lib ingest::source::tests` | 15 passed, 0 failed |
| Quality classification | `cargo test --locked --lib ingest::pipeline::quality_comparison_tests` | 11 passed, 0 failed (including unchanged WavPack test) |
| Media policy, DST, timeouts, WMA Voice | `cargo test --locked --lib media::tests` | 5 passed, 0 failed |
| Full API library suite | `cargo test --locked --lib` | 262 passed, 0 failed |
| Watcher/janitor classification + disjointness | focused `job_handlers` and `ingest::janitor` tests | all passed |
| Media conversion suite (AAC, AIFF, ALAC, M4B, MKA, OGA, WMA, DFF, 5.1) | `cargo test --locked --test media` | 11 passed, 0 failed |
| AIFF end-to-end ingest | `bash scripts/dev-db.sh run --test ingest aiff_source_is_normalized_published_and_recorded_as_lossless` | 1 passed, 0 failed |
| Formatting | `cargo fmt --all -- --check` | clean |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` | clean |
| Python lint | `ruff check --no-cache scripts/` | all checks passed |
| ADR governance | `python3 scripts/adr.py check` | PASS (77 ADRs, 77 index entries) |
| Manifest | `sha256sum -c MANIFEST.sha256` (in `api/`) | exit 0 |

The media suite generated synthetic one-second sources with FFmpeg and asserted
`Normalize`, the MP3 320/48k profile, duration tolerance and a published object
for each represented format. The DSDIFF fixture is a hand-built uncompressed
DSDIFF (`FRM8`/`DSD `, `dsd_msbf`) because FFmpeg has no DST muxer. The 5.1 MKA
fixture asserts the published MP3 has two channels.

## Manual / qualification gaps

The following are not deterministic synthetic tests in the shipped FFmpeg and
remain qualification items, not claimed production proof:

- **APE:** FFmpeg has an APE decoder but no encoder. A public 60.48 s APE sample
  was decoded and converted to MP3 320/48k during planning; no committed media
  fixture was added.
- **DST-compressed DFF:** FFmpeg has no DST muxer. The `dst` codec is classified
  as DSD and tested at the policy level; a real DST DFF conversion is still a
  manual qualification item.
- **WMA Lossless:** no deterministic encoder fixture; classification is tested,
  real-sample conversion is a manual qualification item.
- **Long-form M4B/MKA:** timeout formulas are unit-tested; real long-audiobook
  wall time against the caps is a manual qualification item.

## Completion gate

Command: `make check` (root gate, `scripts/do-prechecks.py --components`)  
Run on 2026-12-13 from `sph.2026-12-13.04`.

Results:

- Distribution checks: PASS (including ADR governance, links, contracts,
  Dockerfile pins, nginx configuration and distribution unit tests).
- API component gate: **PASS** — final run `make -C api prechecks`: 39 checks:
  38 passed, 0 failed, 0 skipped, 1 warning (the pre-existing hygiene warning
  about reviewed binary artwork assets); total 142.3s. The warning is not caused
  by this change.
  - `RESULT: PASS — all checks executed and passed. Evidence for
    repository-server review; no commit, publish or deploy authorization is
    implied.`
- Auth UI gate: PASS (243 tests, build and contract checks).
- CLI gate: PASS (17 checks; 4 recorded policy warnings).
- Admin UI gate: **environmental FAIL before evaluating this change**:
  `toolchain: Node v24.23.0 does not satisfy >=22.23.1 <23`. No Admin UI file was
  changed. The aggregate `make check` therefore exits 2 with
  `FAIL: component gate failed: admin-ui`.
- `make contracts-check`: PASS, no drift.
- `make versions`: PASS, product/API/UI/CLI versions consistent.

The API change is fully covered by the green API component gate. The aggregate
root gate cannot be green in this environment until the host Node version matches
the Admin UI's declared `>=22.23.1 <23` engine; that is an environment constraint,
not a defect in this change and not something this API-only packet should mask.
