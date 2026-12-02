# Supplied reference analysis

This appendix records evidence from the seven supplied files and separates observations from conclusions that require further investigation. It grounds migration and regression requirements without treating an older implementation or proposed format as the new design.

The [aggregate statistics](reference-statistics.json) include source filenames, byte counts, SHA-256 digests, and independently computed counts. The original exports are not bundled. The account archive includes credential material; only aggregate findings belong in this reusable design package.

## 1. Source inventory

| Reference | What it establishes | Design use |
|---|---|---|
| `libraries.md` | Historical physical storage-point definitions, path semantics, staged jobs, supporting data roots, and an access-control preview | Preserve multiple physical points and container-visible paths; replace scheduled promotion delays and avoid importing a logical access-partition model |
| `legacy-user-state.zip` | A concrete schema-version-1 export of users, Catalog evidence, states and listening events | Ground reconciliation, account mapping, counter overlap, and repeated-import requirements |
| `mql-rated-songs.json` | Legacy `anyRating:>0` example with random ordering and a 100-item limit | Inform an authorized cross-user aggregate query; wrapper and final syntax are not binding |
| `mql-users-rated-songs.json` | Legacy `rating:>0` example | Require current-requesting-user rating semantics |
| `mql-users-starred-songs.json` | Legacy `starred:true` example | Require current-requesting-user favorite semantics |
| `duplicate-artists-full.csv` | 547 Artist rows grouped into 140 normalized-name groups | Build identity-resolution and batch/concurrency regression cases |
| `duplicate-artist-report.md` | Narrative interpretation and proposed remediation of that duplicate sample | Preserve reported symptoms; independently qualify causal and merge claims |

Legacy filenames and source fields are reproduced literally here for traceability. New native product names use Track, Release, and Artist.

## 2. Duplicate Artist sample

The CSV independently confirms the following:

| Measure | Value |
|---|---:|
| Rows / distinct Artist IDs | 547 / 547 |
| Normalized-name candidate groups | 140 |
| Excess rows if each group were one identity | 407 |
| Rows having one Track and zero Releases | 521 |
| Groups entirely consisting of one-Track/zero-Release rows | 128 |
| Groups whose canonical names are all identical | 134 |
| Groups whose creation timestamps are all identical | 119 |
| Largest group | 23 rows |

The data supports a substantial repeated-identity-candidate problem, especially around Track-level attribution. It does not prove that all 140 groups can safely merge. Real same-name Artists exist; different source billing strings may describe different structured credits; an oldest row is not inherently the best survivor.

The report says there were 9,445 active Artists and 9,038 normalized names in the queried database, and attributes duplicate creation to the ingestion lookup path. Those total counts and the causal diagnosis are report claims, not recomputed from the CSV. The CSV alone cannot show which code path ran, whether transactions overlapped, or whether existing matching records were consulted.

Two report statements need qualification. Its header says it was generated on January 15, 2025 while the cited creation times are in November 2026. Its assertion that groups always have identical canonical names is broader than the CSV, which has six groups with differing canonical-name strings. Its label of "Production Instance" also does not override the user's clarification that the Rust environment is a test Catalog of approximately 40,000 Tracks.

Do not run the report's remediation SQL as a migration plan. It demonstrates the intended merge pattern but does not fully address identity evidence, all dependent references, conflicting credits, user state, cache/search revisions, correction provenance, or concurrent ingestion. The new Catalog reconciliation service must own those invariants.

Derived regression requirements are: resolve repeated observations within the same batch; prevent races across workers; use normalization to find candidates without a global unique-name constraint; preserve structured credits; test non-Latin names; and never create one Artist per input Track merely because match resolution is ambiguous.

## 3. Historical user-state export

The manifest reports generation at `2026-11-24T21:01:57.081161Z`. All 12 file SHA-256 checksums and manifest row counts match the archive contents.

| Content | Rows |
|---|---:|
| Users | 3 |
| Catalog evidence | 1,919 |
| Entity states | 2,290 |
| Individual Track plays | 1,587 |
| Groups | 1 |
| Static playlists / playlist entries | 0 / 0 |
| Dynamic Playlist exports | 0 |
| Bookmarks / playback settings / equalizer presets | 0 / 0 / 0 |

Catalog evidence consists of 1,904 Tracks, nine Artists, and six Releases. State rows consist of 2,275 Track states, nine Artist states, and six Release states. Every entity-state and play reference has corresponding evidence in this export. This verifies internal coverage of these references, not semantic correctness of the source metadata or completeness of all historical user activity.

There are 1,185 positive Track favorite rows across two users and 1,183 distinct legacy Track IDs. There are also six Artist favorites, one Release favorite, one pinned Release, 1,180 positive Track ratings, and one positive rating each for Artist and Release. The observed rating values range from zero to three; this sample alone does not prove the full allowed source rating scale.

The sum of Track-state cumulative play counts is 2,232. Detailed event rows total 1,587. They are different representations with potentially overlapping coverage. A migration that adds them would have no evidentiary basis. The proposed import system retains their provenance and settles overlap explicitly.

| Populated Track evidence field | Count of 1,904 |
|---|---:|
| Artist, title, Release, Release date, Track number | 1,904 each |
| Duration, file size, legacy file hash, public ID | 1,904 each |
| Artist MusicBrainz ID | 1,523 |
| Release MusicBrainz ID | 930 |
| Track MusicBrainz ID | 0 |

This distribution makes metadata-and-media evidence necessary. A migration that only maps Track MusicBrainz IDs cannot recover these states. A migration using only normalized Artist/title would be unsafe for live versions, covers, remixes, different performances, and edited lengths.

The archive includes account credential and privilege fields. Importing listener state must be separated from provisioning accounts, granting administrator/editor roles, or accepting legacy credentials. No raw users, email addresses, account IDs, credential values, or personal listening-detail rows are included in this package.

Empty playlist and settings files do not mean those capabilities are unneeded. They mean this particular source cannot validate them. Additional representative fixtures are a release requirement.

## 4. MQL examples

Each example has legacy schema version 2, a public enabled definition, random ordering, and a 100-item limit. The substantive queries are `anyRating:>0`, `rating:>0`, and `starred:true`. The user explicitly asked to focus on data and intent, not to preserve the example format.

The new design therefore preserves the query purposes and distinguishes current-user from authorized aggregate semantics. It does not automatically copy legacy field names, the wrapper's entity noun, fixed limit, schema version, or the implication that every public definition may expose everyone's private state. Grammar and canonical naming are finalized in the MQL contract gate.

## 5. Historical storage reference

The historical document defines a Library as a physical point and already supports multiple Storage roots. It distinguishes container-visible paths from host/workstation paths, a useful requirement retained by Storage Volumes. It also states that non-Storage Library types were singletons and describes separate inbound, staging, and insertion jobs.

The new design preserves physical storage breadth but removes the mandatory listener-visible wait between accepted processing and Catalog publication. Multiple inbound points and working storage are supported as physical roles rather than inherited singleton lookups. Review is an exception path, not an obligatory extra promotion cycle for every accepted Release.

The source's group-access configuration was described as unenforced in that C# version. It is historical context, not a feature to inherit. The agreed redesign uses Storage Volumes solely for physical location and capacity within one Catalog.

## 6. Evidence limits and future use

The supplied files establish concrete regression cases and migration data shapes. They do not establish current code correctness, measured ingestion time, measured database bloat, all supported client flows, or a complete inventory of production state. The 900 MB/40,000 versus 350 MB/550,000 database sizes and the reported slow ingestion/test cycle are user-reported motivations, not controlled benchmark results.

Create synthetic fixtures reproducing the important structures and edge cases rather than committing private exports to the implementation repository. Preserve the source digests with migration records so the exact imported package can be identified later. Keep original source files under their existing access controls.

