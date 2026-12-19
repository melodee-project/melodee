# Melodee • Audio sidecar test collection

114 curated sidecar files, including 16 public rip-log examples and 17 sidecars in seven
self-contained release scenarios, plus 13 FLAC generated test audio files and **13 supplemental
local synthetic sidecar examples** kept in matching category subdirectories. File counts include
deliberate repetitions across isolated cases.

## Start here

1. Open `01-original/example.json`. This is the supplied two-track Example Album, preserved byte for byte.
2. Compare it with `03-examples/cue/per-track.cue`, `03-examples/nfo/album.nfo` and
   `03-examples/playlists/release.m3u8`. They describe overlapping facts. A sidecar may contribute
   only part of an album.
3. Open [reference/cases.csv](reference/cases.csv) for one row per curated test file.
   [reference/manifest.json](reference/manifest.json) adds expected field subsets, checksums and
   directory-level scenarios. Read [reference/SOURCES.md](reference/SOURCES.md) before using rip logs
   as evidence.
4. For a complete local test, make a disposable copy of **one** directory under `07-release-tests`.
   Keep the collection outside production inbound folders. Several examples intentionally conflict,
   repeat audio, reference unsafe locations or fail validation. Do not ingest the entire directory as
   a single release.

With a native Melodee build that implements the proposed CLI, run these commands from this directory.

```bash
melodee --parse-sidecar "$PWD/01-original/example.json"
melodee metadata parse-sidecar "02-public-logs/eac/1.8-japanese.log" --explain
melodee metadata parse-sidecar "05-edge-cases/missing-index.cue" -o json
melodee metadata inspect "07-release-tests/04-conflicting-years"
melodee metadata inspect "07-release-tests/05-operator-fix"
```

## Folder guide

| Folder | Curated sidecars | Purpose |
|---|---:|---|
| `01-original` | 1 | Exact original |
| `02-public-logs` | 16 | 10 EAC, 4 XLD and 2 whipper logs spanning multiple versions and languages; also holds 3 supplemental EAC logs |
| `03-examples` | 41 | JSON, CUE, NFO, M3U, M3U8, PLS, XSPF, log, DR and integrity examples; also holds 10 supplemental examples and the new `03-examples/integrity/` folder |
| `04-encodings` | 12 | UTF-8, UTF-16 in both byte orders, BOM variants, CP1251, CP1252, Latin-1, Shift JIS and combining characters |
| `05-edge-cases` | 24 | Conflicting and malformed data, unsafe references, detector failures, exact and over-limit sizes |
| `06-version-dispatch` | 3 | Fictional format variants for testing a registry without claiming real vendor support |
| `07-release-tests` | 17 | Seven isolated test releases with generated audio |

`reference/` holds the per-file table (`cases.csv`), machine-readable expectations (`manifest.json`),
source notes (`SOURCES.md`) and the `OPSnet-LICENSE.md` notice. `SHA256SUMS` covers the curated
collection (including this README); the supplemental local examples are extra files not listed in
`cases.csv`, `manifest.json` or `SHA256SUMS`.

## Release scenarios

Each Track lasts 12 seconds at 44.1 kHz in stereo. There are no descriptive audio tags. The image
contains the same two tones in order, with the second beginning at frame 900 (12 seconds at 75 CD
frames per second). The same audio is deliberately reused across folders. Use independent test state
for ingestion tests to avoid deduplication effects. Short tones may be unsuitable for fingerprinting
or normal music admission policies.

| Directory | Expected observation |
|---|---|
| 01-tagless | The original JSON supplies release and Track fields. Both files match SFV, MD5 and SHA-256. |
| 02-split-image | A 24-second FLAC image maps to two CUE segments. |
| 03-complementary | NFO, playlist and log each supply different evidence. Year 2001 takes precedence over rip date 2024. |
| 04-conflicting-years | A CUE year of 2001 conflicts with JSON year 2002. |
| 05-operator-fix | The same conflict is resolved by a year-only legacy correction. |
| 06-optional-broken-log | An unrecognized optional log does not invalidate an otherwise complete CUE. |
| 07-integrity-mismatch | Only the second SFV entry is wrong. Parsing the SFV alone cannot detect the mismatch. |

## How to read the expectations

These are design targets for testing, not measured parser results. The file list contains independent
extraction cases. Only the seven release scenarios are meant to be combined by directory. Missing
fields in `expect` are unconstrained unless explicitly listed in `absent`. Track numbers in
expectations are normalized integers. Compare Unicode text in NFC. Byte encodings describe the actual
files, even where a detector has insufficient evidence to identify a code page.

- **SUCCESS** and **PARTIAL** describe intended extraction quality. Successful extraction does not
  promise a successful rip or a release ready for publication.
- **INVENTORY** denotes technical evidence only. **NO_METADATA**, **MALFORMED**,
  **UNSUPPORTED_FORMAT**, **UNSUPPORTED_VERSION**, **DECODE_FAILED**, **AMBIGUOUS**,
  **LIMIT_EXCEEDED** and **UNSAFE_REFERENCE** identify the behavior to investigate.
- **REVIEW** signals a policy decision or conflict. **EXTENSION** marks optional parser coverage.
  **PROPOSED** is a draft schema example. **TEST_ONLY** needs a fictional test registry. These labels
  are independent of the final CLI enum and exit codes.
- A case with intentionally bad source data still has a correct file digest in the manifest. Verify
  the curated collection on Linux with `sha256sum -c SHA256SUMS`. Avoid changing encodings or line
  endings in your editor.

## Supplemental local synthetic examples

These earlier synthetic examples were added locally in addition to the curated collection and placed
in matching category folders. They are not part of `reference/cases.csv` or
`reference/manifest.json`.

| File | Type / purpose |
| --- | --- |
| `03-examples/cue/cue-per-track-exact-audio-copy-v1.6.cue` | EAC v1.6-style CUE sheet with one `FILE` per track; CRLF |
| `03-examples/cue/cue-single-file-exact-audio-copy-v1.6.cue` | EAC v1.6-style single-FLAC-image CUE sheet with `INDEX 00` pregaps and `INDEX 01` starts; CRLF |
| `03-examples/playlists/playlist-m3u-exact-audio-copy-v1.6.m3u` | EAC v1.6-style M3U playlist with `#EXTM3U`, `#PLAYLIST`, `#EXTART`, `#EXTALB`, `#EXTDATE`, `#EXTINF`; CRLF |
| `03-examples/playlists/playlist-m3u8-exact-audio-copy-v1.6.m3u8` | UTF-8 M3U8 playlist example with a non-ASCII title; LF |
| `03-examples/nfo/metadata-nfo-kodi-album-v1.nfo` | Kodi/XML-style album NFO with release tags and a numbered tracklist; LF |
| `03-examples/integrity/checksums-sfv-inventory-v1.sfv` | SFV CRC32 checksum inventory (valid 8-hex CRCs); CRLF |
| `03-examples/json/metadata-json-sidecar-v1.json` | Normal JSON metadata sidecar (title, albumArtist, date, tracks); LF |
| `03-examples/json/metadata-melodee-override-v1.json` | Melodee metadata-override sidecar example; copy/rename to `melodee-metadata.json` to test the reserved override filename; LF |
| `03-examples/quality/quality-dr-score-v1.txt` | DR/quality text log (`Analyzed: Artist / Album`, DR rows, numbered tracks); CRLF |
| `03-examples/quality/quality-aucdtect-v1.txt` | auCDtect-style quality text with `FILE:` entries; CRLF |
| `02-public-logs/eac/exact-audio-copy-v1.6-full-extraction.log` | Full EAC V1.6 extraction log with artist / album line, TOC, CRCs, AccurateRip, checksum; CRLF |
| `02-public-logs/eac/exact-audio-copy-v1.0-beta.log` | Pre-existing UTF-16LE EAC V1.0 beta log |
| `02-public-logs/eac/exact-audio-copy-v1.6.log` | Pre-existing short EAC V1.6 log |

Supplemental notes:
- These are examples, not one album folder: several files describe conflicting metadata or reference
  audio/image files that are not present here. Copy only the sidecars you need into a test album
  directory alongside matching audio files.
- `melodee-metadata.json` is the reserved override filename (`OVERRIDE_JSON_NAME`); the supplemental
  example is named `metadata-melodee-override-v1.json` so it is descriptive here, and must be
  copied/renamed to `melodee-metadata.json` in a test album folder to activate override precedence.
- Line endings intentionally mix CRLF (Windows/EAC) and LF (UTF-8 examples) to exercise parsing.
- The supplemental CUE files, M3U files, JSON tracks, and logs refer to synthetic files such as
  `01 - Opening Track.flac`, `02 - Second Track.flac`, `example-album-image.flac`.
