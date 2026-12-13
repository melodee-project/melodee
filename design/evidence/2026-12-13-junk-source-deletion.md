# Junk source deletion — review-queue investigation and cleanup (2026-12-13)

Evidence record for [ADR-0078](../ADR/0078-junk-source-deletion-on-ingest.md).
Production installation `music.shildreth.com`, database `melodee_cma`.

All database access was read-only except the final cleanup, which the project
owner instructed. File inspection was performed inside the running API container
with `ffprobe`/`ffmpeg`; nothing was moved or deleted during the investigation.

## 1. Queue at the start of the investigation

```
total_open 5182
source.incomplete                 2619   2026-12-07 .. 2026-12-13
ingest.membership_variant_conflict 1465  2026-12-07 .. 2026-12-08
audio_invalid                      713   2026-12-11 .. 2026-12-13
ingest.track_title_invalid         194   2026-12-07 .. 2026-12-11
ingest.release_title_invalid        95   2026-12-08 .. 2026-12-11
ingest.identity_ambiguous           47   2026-12-10 .. 2026-12-12
ingest.identity_conflict            29   2026-12-09 .. 2026-12-11
media.tool_failed                   15   2026-12-09 .. 2026-12-10
media.unsupported                    5   2026-12-08 .. 2026-12-10
```

## 2. Media-defect subset (733 rows, 730 unique paths)

```
review_rows=733  unique_paths=730  unique_existing=107  unique_missing=623
extension mix: 729 mp3, 1 flac
```

No zero-byte files and no files under 1 KB among them.

## 3. Full-decode result for the 107 existing files

`ffmpeg -nostdin -v error -i <file> -map 0:a:0 -f null -`

```
checked=107  ok=0  corrupt=107
  96  [mp3float] Header missing
  10  [mjpeg] dqt: len 65013 is too large
   1  [flac] invalid residual
```

The `mjpeg` group was re-tested with the picture stream excluded
(`-vn -map 0:a:0`): **10/10 decoded cleanly**. Their audio is valid; only the
embedded cover art is damaged. This is the false positive corrected by
ADR-0078-C04.

## 4. Scope of the whole queue

```
review_rows=5182  unique_paths=3303  existing=123  missing=3180  zero_byte=0  under_1kb=0
```

96% of the paths a review refers to no longer exist: the drop directory was
consumed after ingest while the review row stayed open.

## 5. Concentration of corrupt media

`audio_invalid` spans 19 collections, dominated by one:

```
VA - Super Eurobeat Collection Vol.001-Vol.250 (1990-2018).MP3.[320kbps]-EICHBAUM  606
Olivia Dean - The Art of Loving (2025)                                              12
Emotionz x Deceo - Imagination Is A Hell Of A Drug (2026)                           12
Alfonzetti - Going For The Kill (2026)                                              10
Harpyie (Germany)                                                                   10
```

The Super Eurobeat set alone is 85% of all corrupt media, consistent with a single
damaged batch rather than pervasive corruption.

## 6. Cleanup applied (owner instruction, 2026-12-13)

Export first, then delete. The export is retained at
`/home/melodee/junk-reviews-20261213.csv` on the production host (733 rows:
id, public_id, reason_code, state, created_at, source_path).

```sql
delete from ingestion_review
 where state='open' and reason_code in ('audio_invalid','media.unsupported','media.tool_failed');
-- DELETE 733
```

Queue after: **4,449 open** (`source.incomplete` 2,619 +
`ingest.membership_variant_conflict` 1,465 + title rules 289 + identity 76).

`ingestion_review_field` rows were removed by the existing `ON DELETE CASCADE`.

## 7. What this evidence does not claim

- No claim that the remaining 4,449 cases are invalid media; they are metadata,
  identity and title decisions (section 1).
- No production ingest of the ADR-0078 code path has been observed yet; the
  behaviour is verified by the 56-test disposable-database ingest suite.
