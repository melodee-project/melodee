# Sidecar metadata discovery

Melodee reads bounded metadata sidecars from a release directory automatically.
The same Rust parsers and field resolver also power local diagnostics in the
`melodee` executable, so an unfamiliar file can be examined without a server,
credentials, PostgreSQL, audio, or an internet connection.

This is evidence and review. A sidecar never authorizes a filesystem operation, a
CUE cut, a storage path, or an operator override. Automatic ingestion still
verifies audio and CUE boundaries itself.

## Diagnose one file

```bash
melodee --parse-sidecar "/home/steven/Music/Incoming/Example Album/rip.log"
melodee metadata parse-sidecar "/tmp/Example Album/rip.log"
melodee metadata parse-sidecar rip.log --verbose --explain
melodee metadata parse-sidecar rip.log -o json
melodee metadata parse-sidecar rip.log --parser generic.log
melodee metadata parse-sidecar rip.log --show-metadata
melodee metadata parse-sidecar rip.log --show-metadata --out /tmp/preview.json
```

The root shorthand and `metadata parse-sidecar` run the same path. Single-file
mode reads only the named file. It does not inspect the audio, CUE references,
neighbouring files, or a configured server.

The default report starts with the result and a plain-language reason, then the
file facts, parser, detected application and version, extracted fields with their
source lines, track rows, diagnostics, exact counts, and a recommended next step.
`--verbose` adds every recognized parser candidate and the parsers that rejected
the content. `--explain` prints the recorded decode, detection, parsing, and
resolution events rather than reconstructing a story from the final values.

`--parser ID` forces a registered parser for diagnosis. The report records that
it was forced and what normal detection selected. Forcing a parser does not
increase its confidence, bypass a size limit, or make malformed data acceptable.
Use `melodee metadata parsers list` to see registered IDs and capabilities.

`--show-metadata` prints only the normalized JSON contribution. Warnings remain
on stderr. If a recognized format has no descriptive contribution (for example
an SFV inventory), no document is printed and the command has nothing to export.
`--out FILE` writes a report or document only when requested and refuses to
replace an existing file or the input itself.

### Outcomes and exit codes

| Outcome | Meaning | Exit |
|---|---|---:|
| `SUCCESS` | Applicable evidence was extracted reliably | 0 |
| `PARTIAL` | Usable data was recovered with a diagnostic | 0, or 4 with `--strict` |
| `UNSUPPORTED_FORMAT` | No suitable registered parser or safe fallback | 4 |
| `UNSUPPORTED_VERSION` | Known application family, no safe interpretation | 4 |
| `AMBIGUOUS` | Equally strong interpretations cannot be distinguished | 4 |
| `MALFORMED` | Recognized structure is invalid with no usable recovery | 4 |
| `NO_METADATA` | Recognized input has no usable contribution | 4 |
| `DECODE_FAILED` | Required text cannot be decoded without risking corruption | 4 |
| `LIMIT_EXCEEDED` | A documented safety bound prevents processing | 4 |
| `IO_ERROR` | Missing, unreadable, or unwritable path | 5 |

Invalid invocation, including an unknown parser ID or a server option on a local
command, exits 2. A parse failure still produces the machine or human report.
The diagnostic report schema is versioned separately from the metadata document
schema and is published at
[`diagnostic-report-v1.schema.json`](https://github.com/melodee-project/melodee/blob/main/shared/melodee-metadata/schema/diagnostic-report-v1.schema.json).

## Recognize what was understood

The shipped parsers are visible with:

```bash
melodee metadata parsers list
melodee metadata parsers show eac.log
```

The current families are CUE (`cue`), CDRDAO TOC (`toc`), JSON legacy sidecars
(`json`), NFO (`nfo`, including Kodi XML, scene dotted headers, and numbered
tracklists), FFmpeg FFmetadata (`ffmetadata`), LRC synchronized lyrics
(`lyrics.lrc`), M3U/M3U8 (`playlist.m3u`), PLS (`playlist.pls`), XSPF
(`playlist.xspf`), Exact Audio Copy (`eac.log`), XLD (`xld.log`), EZ CD Audio
Converter (`ezcd.log`), whipper (`whipper.log`), dBpoweramp (`dbpoweramp.log`),
CUETools/CUERipper (`cuetools.log`), a conservative generic log fallback
(`generic.log`), DR/auCDtect/ReplayGain quality text (`quality.text`), SFV
(`sfv`), MD5/SHA-1/SHA-256 checksum manifests (`checksum`), FLAC Fingerprint
(`ffp`), and AccurateRip/CTDB (`accuraterip`). Detection uses positive content
evidence. A file extension or application filename is a hint, not proof.
Mixed-case extensions and recognizable misnamed text are handled by content.

Exact Audio Copy layouts are claimed for the reviewed observed versions: legacy
2006 header, 0.99, 1.0 beta, 1.5, 1.6, and 1.8. XLD dates represented in the
reviewed collection are 20090320, 20100711, 20161007, and 20170729. whipper
versions represented in the reviewed collection are 0.7, 0.9, and 0.10. Other
versions require positive family recognition and are reported as an unverified
subset with a warning. They do not silently inherit version-specific claims.
EZ-CD, dBpoweramp, and CUETools are separate families and are not evidence for
EAC.

The supplied design collection also contains fictional version-dispatch log
fixtures (`06-version-dispatch`) and Shift-JIS samples that are not production
parser claims. They remain useful as extension and negative coverage.

## Precedence, conflicts, and corrections

Release fields use the existing per-field precedence, generally explicit
operator corrections, then CUE, recognized JSON, NFO, embedded tags, applicable
playlist evidence, rip logs, quality text, and low-confidence directory or
filename fallbacks. Track fields use their own order; playlist order and filename
are fallbacks, not vetoes of a CUE title or explicit embedded tag.

Canonical Unicode and typography are compared without rewriting the display
value. Artist billing inversion, curly quotes, whitespace, and release-type
suffixes do not create false conflicts. A strong disagreement is retained in the
document and keeps release readiness false. The deterministic precedence value
can still be displayed for review, but it does not erase the competing claims.

The visible file `melodee-metadata.json` at a release root is the operator
correction file. Its legacy fields and scoped v2 overrides have the existing
priority and can resolve a conflict. A correction targeting a track must identify
one track. A number repeated across files is ambiguous until a file is supplied.
Corrections never change which file a track points to. Generated output,
ordinary JSON, and self-declared provenance never gain this authority.

The versioned normalized document is a preview and interchange representation,
not an instruction. A v2 document found as an ordinary sidecar is reported as
document output and is not ingested recursively. Its `generatedBy`, parser IDs,
or provenance strings do not prove anything about authority.

## Automatic ingestion

A watched drop does not require a CLI step. Source discovery reads bounded
sidecars, tags and name evidence, and the shared resolver produces the normalized
v2 document. Before Release and Track input is built, the document is written to
a private run-owned staging file outside all watched inputs, validated there and
read back. Construction uses that validated representation, so the staged result
is not an unused report.

The staging file is bound to the job attempt, removed on success, error, retry
and cancellation, and never participates in watcher signatures, receipts or drop
cleanup. A staging failure is a diagnostic, not a reason to reject otherwise
valid audio. The visible `melodee-metadata.json` remains the only operator
correction file; generated staging is not discovered as a sidecar.

Technical CUE boundaries, source digests, paths and publication still come from
verified source observations. The document can describe candidate metadata but
cannot authorize a cut, redirect a file or supply trusted source identity.

## Directory commands

```bash
melodee metadata inspect "/tmp/Example Album"
melodee metadata generate "/tmp/Example Album" --out /tmp/Example.md.json
melodee metadata validate /tmp/Example.md.json
melodee metadata scan /home/steven/Music --recursive --report-unsupported -o json
```

`inspect` is read-only. It shows each source outcome, the resolved fields and
tracks, conflicts, missing required fields, and evidence gaps. `generate` emits
the normalized v2 document and refuses to emit an empty or misleading document.
`validate` distinguishes schema validity from release readiness and accepts
untagged legacy metadata and explicit v2 documents. It does not apply overrides.

Local directory commands do not run media probes. They report that gap instead of
claiming they have the same tag evidence as server ingestion. Supplying only the
directory does not contact a server or resolve a Storage Volume.

`scan --recursive` applies aggregate entry, candidate, release, and decoded-byte
budgets in addition to per-file limits. It skips symbolic links, reports
truncation, continues after malformed files, and sorts its output. Its exit is 0
when every inspected candidate is supported or partial, 4 when any candidate is
unsupported or failing, and 5 when traversal or a file read fails.

## Encoding and safety

UTF-8, UTF-8 with BOM, UTF-16 LE/BE with BOM, inferred UTF-16, CP1251, and a CP1252
candidate are evaluated within bounds. A BOM is conclusive. CP1251 and CP1252
are compared byte by byte: bytes that decode identically in both code pages
(such as `0x96`, an en dash in each) are accepted and labelled
`CP1251/CP1252 shared`, while differing bytes are used only when one
interpretation has clear evidence. An otherwise ambiguous (for example
Shift-JIS) byte stream is reported rather than converted into plausible-looking
but corrupt metadata. Heuristic UTF-16 and single-byte selections are explicitly
marked inferred or assumed; an uncertain single-byte decode is not silently
presented as verified. Ambiguous diagnostics name the competing code pages and
the byte offset and source line of the first differing byte. Invalid bytes omit
the affected values instead of replacing them with plausible text. For a
stubborn CP1251 or newer vendor encoding, preserve the original bytes and supply
a sample; do not re-save it through an editor that changes line endings or
replaces characters.

CUE and playlist references that are absolute, remote, drive-qualified, or
contain parent traversal are refused. NFO DTD and entity declarations are not
resolved. No input is executed, no URL is fetched, and no XML external resource
is read. Display text is sanitized for terminal controls and bidirectional
overrides, including in diagnostics and report excerpts.

The shared limits are 256 KiB per sidecar, 4,096 characters per line, 1,000 CUE
tracks, 2,000 playlist entries, 2,000 source files, and release discovery depth
3. A generated metadata document has its own 8 MiB/2,000-track bound. Exceeding a
bound is reported; required content is never silently truncated.

## Year example

A 1981 release ripped in 2024 is not a 2024 release. An EAC extraction header
such as:

```text
EAC extraction logfile from 19. December 2024, 14:05
```

produces a `RIP_DATE_IGNORED` diagnostic. If `Artist / Album` is present, those
fields may be extracted, but the release year remains absent unless an explicit
`Year:` field, CUE `REM DATE`, release JSON/NFO, embedded year, or directory year
evidence supplies it. The diagnostic report includes the actual line number so
the ignored value can be traced back to its source.

## Operator troubleshooting

1. Run `melodee metadata parse-sidecar FILE --explain`.
2. If no parser matched, check that the file is text, not a renamed archive, and
   inspect with `melodee metadata parsers list`.
3. If the version is unsupported, keep the original bytes. Do not use a different
   application's parser as evidence.
4. If a value conflicts, inspect the surrounding release with
   `melodee metadata inspect DIRECTORY`. Apply a precise correction through the
   existing operator workflow; do not edit generated JSON.
5. If `--show-metadata` emits nothing, use the diagnostic report to determine
   whether the file is inventory-only, unsupported, or malformed. A valid format
   need not supply descriptive metadata.

No command in this workflow starts an ingest, writes to an inbound directory, or
edits a visible operator file.
