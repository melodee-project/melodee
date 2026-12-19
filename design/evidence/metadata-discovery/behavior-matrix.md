# Metadata discovery behavior matrix and migration record

Baseline: branch `sph.2026-12-19.01`, HEAD
`213ead3bae483ba2b50ba37a4385806565221cee` (recorded before implementation).
The baseline had bounded parsing and merge code in `api/src/ingest/source.rs`,
`api/src/ingest/metadata/`, with no local CLI metadata engine.

The existing API source tests are the characterization set: 35 source tests were
executed before replacing the parser implementations and used as the regression
baseline. The table maps the existing components to their replacement.

| Baseline behavior | Replacement | Regression evidence |
|---|---|---|
| 256 KiB sidecar, 2,000 files, depth 3, 1,000 CUE tracks, 2,000 M3U entries, 4,096-character lines | Shared `melodee_metadata` constants and engine bounds | `tests/fixtures.rs`, CLI boundary tests |
| UTF-8, UTF-8 BOM, UTF-16 LE/BE, inferred UTF-16, CP1251 and legacy fallback | Shared decode-once with declared/inferred/assumed distinction; ambiguous single-byte input is an explicit decode failure | `decode` unit tests and CLI binary report |
| CUE release/track fields, quotes, `REM DATE`, FILE basename matching, INDEX 01, one-image single-file detection | Shared `cue` parser plus technical structure retained only for ingestion validation | CUE API tests, fixture `cue-single-image` |
| JSON release and track aliases, integer/string positions, override filename exclusion | Shared `json` parser and scoped v2 operator overrides; duplicate keys are errors | API JSON test, `resolution` and CLI correction tests |
| NFO XML-style fields, entities, plain keyed fields and numbered tracklist; DTD refusal | Shared `nfo` parser; external entity declarations refused | API NFO tests and fixture `nfo-xml` |
| M3U/M3U8 directives, EXTINF, safe relative paths and entry order | Shared `playlist.m3u` parser; unsafe references remain an ingestion error | API playlist tests and CLI unsupported/inventory cases |
| EAC/XLD/EZ-CD/generic log key/value and artist/album forms | Shared `rip-log` family with separate application parsers and `generic.log` fallback | Supplied-corpus test, fixture `eac-v1.6-observed-layout`, API log tests |
| DR/auCDtect text and numbered tracklists | Shared `quality.text`, no metadata from DR/checksum values | API quality test and source tests |
| SFV CRC shape and inventory only | Shared `sfv` inventory items; parsing never verifies bytes | API SFV test and fixture `sfv-inventory` |
| Directory, ancestor, filename and tag completion | API adapters retain source identity and probing; CLI uses local filename/directory evidence and reports the unprobed tag gap | API source tests, CLI inspection tests |
| Operator reserved file highest priority, ordinary JSON not authoritative | Adapter assigns operator role only to the reserved root file; generated/ordinary v2 documents are never evidence | API operator test, CLI correction scenario |
| CUE single-image segments and safe cuts | Technical split validation remains ingestion-owned on verified audio; the document is not split authority | API single-file CUE tests |
| Conflict names and review behavior | Shared resolver retains competing claims and unresolved status; existing API review fields remain authoritative | API conflict test, shared resolution tests, CLI conflict inspection |

## Intentional behavior changes

1. A generic rip-log date is not a release year. A 1981 release ripped in 2024
   remains 1981 only when explicit year evidence exists.
2. JSON `date` is accepted as structured release-date/year evidence; a rip-log
   extraction date is not.
3. JSON duplicate keys are explicit errors rather than last-key-wins.
4. An explicit unsupported `schemaVersion` is an unsupported version and never
   falls back to legacy aliases.
5. Ordinary v2 documents are output, not evidence; they cannot contribute
   metadata or override authority when found in an inbound directory.
6. Strong conflicting values remain in `conflicts` and invalidate readiness even
   when deterministic precedence supplies a display value.
7. A track correction with a non-unique position does not apply; it must name a
   file or otherwise identify exactly one track.
8. Ambiguous legacy single-byte decoding is diagnosed rather than fabricated.

## Delivered versus qualified

Implemented and locally tested: the shared crate, supplied EAC/XLD recognition,
reviewed fixture subset, CLI parse/list/show/inspect/generate/validate/scan and
the API parser adapters. The shared resolver now supplies final release and
track title/position/disc decisions and conflicts. Ingestion serializes the
typed document into a private run staging file outside watched inputs, validates
the serialized bytes, reads the document back and constructs Release/Track input
from that representation. Staging is removed on normal success, error and
cancellation paths.

Technical CUE boundaries and source identity remain ingestion-owned and are
never read from the document. Existing API adapter logic still prepares track
performance billing and compilation classification; those fields are not yet
fully represented as multi-valued shared claims. Database-backed ingestion and
watcher acceptance were run with the disposable harness (59/59 ingest tests,
7/7 auto-ingest tests, and the inbound metadata action test), while the full
API gate still reports database suites as gaps when run without that harness.
