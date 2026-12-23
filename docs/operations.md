# Operations and troubleshooting

This runbook covers a qualified release installation and the disposable local
development stack. They are different topologies: the development stack
(`./scripts/dev`, Mailpit, test fixtures, loopback port 8443) must never be
presented as the supported release. The release uses `compose.yaml` and
`scripts/system.py`. Both share the same images and edge templates only where
explicitly stated.

## Supported commands

```sh
python3 scripts/system.py status
python3 scripts/system.py stop
python3 scripts/system.py start [--candidate]
python3 scripts/system.py pull [--candidate]
python3 scripts/system.py preflight [--candidate]
python3 scripts/system.py install [--resume] [--candidate]
python3 scripts/system.py storage-check
python3 scripts/system.py storage-init --name Library --kind local [--candidate]
python3 scripts/system.py ready
python3 scripts/system.py bootstrap --name "Administrator" [--candidate]
python3 scripts/system.py smoke
python3 scripts/system.py db-backup        # database-only, not a recovery point
python3 scripts/recovery.py backup|verify|restore ...
```

`status`, `stop`, `smoke`, `db-backup`, `storage-check` and `ready` deliberately
skip the qualification gate, so a broken lock, TLS setup or storage mount can be
diagnosed and shut down safely. Deploy actions (`pull`, `install`, `start`,
`storage-init`, `bootstrap`) require a qualified lock or an explicit
`--candidate` on a fully pinned candidate; append `--candidate` to those
commands while the current lock is `candidate`. In external mode, `pull` also
retrieves the configured PostgreSQL client image, and `preflight` validates the
real external database (server version, credentials, permissions, extension and
TLS) without writing.

## Database topology and ownership

`python3 scripts/system.py status` prints `Database mode: bundled` or
`Database mode: external` and, for external, the credential-free target.

| Aspect | Bundled | External |
| --- | --- | --- |
| Server lifecycle | Melodee Compose project | Installation owner |
| Database/role creation | `config/postgres/init/` and system tooling | Installation owner (manual SQL) |
| Server version upgrades | Distribution decision, not automatic | Installation owner |
| Server-level backup/PITR | Operator, via the bundled volume | Installation owner's process |
| Melodee dump/restore | `system.py db-backup`, `recovery.py` | Same, using the configured client image |
| Stop/uninstall | Stops the project; volumes remain unless explicitly removed | Melodee never stops or deletes the external server or its data |
| Secrets | Generated in the private `.env` | Owner-provisioned URLs in the private `.env` |

`system.py stop` stops Melodee services only. In external mode there is no
bundled `postgres` container, so stopping or recreating the Melodee stack cannot
affect the external server. Removing Compose volumes likewise cannot touch it.
There is no supported command that drops the external database or role; an owner
who wants to delete their database does so through their own PostgreSQL
administration process after their own backups.

External database TLS CA material lives below `MELODEE_DB_TLS_CA_PATH`
(default `config/db`), is mounted read-only, and must never be committed.

## Status and logs

```sh
python3 scripts/system.py status
docker compose ps
docker compose logs --tail 200 api
docker compose logs --follow --since 10m api
docker compose logs --tail 100 proxy
```

The API writes structured logs to stderr only; they are never stored in
PostgreSQL. The release compose file sets `MELODEE_LOG_FORMAT=json` and
`MELODEE_LOG_FILTER=info`; container logs rotate at 10 MiB × 3 by default. Use
`MELODEE_LOG_FILTER=melodee_api=debug,info` temporarily when more detail is
needed, then restore `info`.

Every request gets an `x-request-id` (reused from the edge when it is
well-formed) and a matching `http_request` span. Handler logs emitted while
serving that request carry `request_id`, so a failing response can be joined to
its server-side warning or error without logging headers or bodies.

| Field | Emitted by | Use |
| --- | --- | --- |
| `request_id`, `method`, `path`, `status`, `elapsed_ms` | HTTP access log and request span | Find the failing request and its status/latency; use `x-request-id` from the response. |
| `job`, `kind`, `attempt`, `owner`, `lease_ms`, `timeout_ms` | `job claimed` | Confirm which worker picked up work and whether it started. |
| `job`, `kind`, `attempt`, `state`, `reason`, `terminal_failure`, `elapsed_ms` | `job finished` | Diagnose retries (`retry_scheduled`), terminal failures (`failed`), cancellation and run time. Failures log at `error`, retries/cancel at `warn`. |
| `source`, `tracks`, `reviews`, `terminal` | `release ingested` | Confirm what an ingest job actually published or reviewed. |
| `source`, `reason`, `missing` | `ingest source rejected` / `ingest source incomplete` / `ingest failed` | See why a dropped release did not publish, including the missing required fields. |
| `candidates`, `enqueued`, `skipped`, `removed`, `deferred`, `consumeFailed`, `consumeReason`, `purged`, `ancestorsRemoved`, `ancestorsDeferred`, `pruneFailed`, `pruneReason`, `deleteVideos`, `videoFilesDeleted`, `videoOnlySkipped`, `videoDeleteFailed`, `videoDeleteReason` | `auto-ingest scan` | See what a watcher scan found, queued, consumed, cleaned up and did to video files. Idle scans do not log; failures log at `warn`. |
| `reason` | scheduler, storage and notification warnings | Stable reason codes; the same code is stored on the job/attempt row. |

Typical first checks:

```sh
# Follow one request through the API log (release JSON logs; dev text logs work too).
docker compose logs api | grep <request-id>

# Find the start and finish of a job.
docker compose logs api | grep <job-public-id>

# See terminal failures and retryable attempts without the access-log noise.
docker compose logs api | grep -E 'ERROR|WARN'
```

Durable evidence that outlives the container log window is in `job`,
`job_attempt`, `ingestion_operation`, `ingestion_attempt`, `ingestion_effect`
and `operations_audit`; use them when a report, retry or audit entry needs to
survive a restart or log rotation. Logs can contain requester metadata and
paths. Treat them as sensitive; do not paste raw logs, environment files,
tokens, database dumps or media paths into a public issue. `/healthz` is process
liveness only. `/readyz` requires the database and a writable registered Storage
Volume. An exited `schema-check` with status 0 is expected; the CLI is not a
daemon.

## Storage permissions and mount loss

Storage is group-shared, not world-writable:

- `MELODEE_LIBRARY_PATH` and `MELODEE_INBOUND_PATH` are mode 2770 (setgid) and
  owned by `MELODEE_STORAGE_GID`.
- The API image runs as its own unprivileged user and joins that group.
- `python3 scripts/system.py storage-check` runs a write probe as the API
  identity and names the failing path.

| Symptom | First checks |
| --- | --- |
| `storage-check` says "not writable" | Compare `ls -ldn` group/mode with `MELODEE_STORAGE_GID`; fix the mount group, do not `chmod 777`. |
| `/readyz` storage not ok | Is the volume mounted, and is the `.melodee-volume` marker present and readable? Check `docker compose logs api` for the storage error. |
| NAS mount disappeared behind the directory | Stop the API/ingest, remount, verify the marker and expected files, then restart. Do not register a new empty directory under the same identity. |
| `storage init` refuses a marker | The marker belongs to another volume. Restore the correct mount/marker or use an explicit reviewed `--public-id`; never edit the marker by hand. |

## Ingest failures

1. Confirm the inbound path is mounted and writable (`storage-check`).
2. Confirm the source is inside the registered volume: the API registers
   `/media/library`; inbound is mounted at `/media/inbound`.
3. Inspect the job state, not just the HTTP response:
   `docker compose logs --tail 200 api` and the Admin UI → Operations → Jobs.
4. A duplicate/byte-identical file is expected to be skipped, not duplicated.
5. Do not delete the database or volume to clear a failed job. Correct the source
   or mount and retry; failed jobs keep their diagnostics.

## Review queue cleanup

Admin UI → Catalog Corrections shows two queue-wide figures independent of the
current page or the page filter: `reasonCounts` (open cases by reason code) and
`openTotal` (all open cases). The page text filter narrows only the loaded rows,
never those totals.

Select one or more open rows and use **Delete selected**. The confirmed action
removes the queue items, deletes a linked canonical Track through the ADR-0048
cascade when the case has a committed Track (the API default is
`deleteTracks: true`), and returns any Release that now fails the
persisted-observation completeness check as `releasesMarkedIncomplete`. A
request accepts 1–100 review ids; already-closed or unknown ids are skipped, so
a replay is idempotent. The equivalent CLI command is
`melodee admin catalog reviews-delete ID... --yes`.

## Sidecar metadata diagnostics

Automatic ingestion reads bounded CUE, JSON, NFO, playlist, rip-log, quality and
integrity sidecars together with tags and name evidence. The shared parser and
field resolver are also available locally:

```bash
melodee --parse-sidecar "/home/steven/Music/Incoming/Example Album/rip.log"
melodee metadata parse-sidecar rip.log --explain
melodee metadata parse-sidecar rip.log -o json
melodee metadata parsers list
melodee metadata inspect "/home/steven/Music/Incoming/Example Album"
melodee metadata scan /home/steven/Music --recursive --report-unsupported
```

These commands do not need a server, credentials, PostgreSQL, audio or a network.
The report identifies the application and version when evidence supports it, the
selected parser and why, extracted values with line locations, ignored dates,
conflicts, counts and the next step. `--show-metadata` emits only the normalized
v2 contribution; warnings stay on stderr. Outcomes and exit codes are stable:
`SUCCESS`, `PARTIAL`, `UNSUPPORTED_FORMAT`, `UNSUPPORTED_VERSION`, `AMBIGUOUS`,
`MALFORMED`, `NO_METADATA`, `DECODE_FAILED` and `LIMIT_EXCEEDED` use the meanings
documented in the [sidecar guide](metadata-discovery.md); invocation errors exit
2 and I/O errors exit 5.

A generic extraction or verification date is never a release year. An unsupported
optional log does not block valid audio, while unresolved strong conflicts and
missing required fields retain the existing review flow. The visible
`melodee-metadata.json` remains the operator correction file; generated JSON does
not grant authority and must not be placed in inbound storage. Local directory
inspection does not probe embedded audio tags and says so explicitly.

See [sidecar metadata discovery](metadata-discovery.md) for the family/version
matrix, confidence and precedence rules, encoding caveats, correction behavior,
limits, safe sample submission and the worked rip-date example. Parser extension
and schema evolution are covered in the
[metadata development guide](metadata-development.md).

## Inbound review and ingest diagnostics

Admin UI → Ingest → Inbound can explain why a directory or file is not being
processed. Each row shows open-review badges; **Why not processed?** opens a
read-only diagnostics dialog with the open review reasons and missing fields,
affected review cases linked to the catalog review pages, the exact watcher/ingest
state for the selected path and the latest watcher scan summary (including
ignored loose drop-root audio).

The equivalent diagnostics API call is
`GET /api/v1/admin/storage/inbound/reviews?volume=<uuid>&path=<relative>&limit=50&reviewLimit=50`;
it requires both `admin_storage` and `admin_catalog`. The `path` query parameter
is inbound-relative (absolute and traversal paths are rejected); recorded review
source paths are normalized against the volume inbound root, and absolute
container paths are never returned (ADR-0093).

The diagnostics dialog also exposes operator actions for a stuck path
(`POST /api/v1/admin/storage/inbound/actions`, requiring both capabilities):
**Retry now** enqueues ordinary ingest and refreshes watcher state, **Ignore /
quarantine** marks the path skipped without deleting media, **Unignore /
re-discover** clears scan state, and **Save metadata & retry** writes the
bounded `melodee-metadata.json` override sidecar (title, artist, year and track
mapping) before retrying. Review resolution/rejection re-arms the source
automatically and no longer requires a manual re-drop. Every action is audited
and preserves the inbound path boundary (ADR-0094). Watch state is evaluated
against the source policy revision, so a parser improvement re-evaluates stale
terminal failures once instead of leaving them skipped forever.

Inbound scans now report ignored drop-root files by category (audio, `.m4b`
audiobook container, downloader state, metadata/artwork, non-media), residual
media-free directories, and excluded audiobook/spoken-word sources with a stable
reason instead of repeated `source.incomplete` reviews. Excluded sources remain
outside the music catalog and follow the existing janitor/report policy; no
blanket deletion is introduced (ADR-0079, ADR-0084, ADR-0094).

## Artwork discovery and replacement

The Admin UI supports finding a missing cover or Artist image, replacing a
flagged image with a reason, restoring retained revisions, and selecting covers
across pages in Artist Overview. A bounded **Find missing artwork** schedule is
installed idempotently and appears under Operations → Schedules; preview is
metadata-only and Run now creates a bounded manual sweep. Providers are disabled
by default and never run on ingestion, page-read or playback paths. See
[Artwork discovery and replacement](artwork-manager.md) for operator setup,
limits, recovery and rollback.

## Missing artwork and duration reports

Reports → **Releases without artwork** and Reports → **Artists without an artist
image** list owners with no current `primary` artwork, so the report agrees with
what clients are served. A row that still has `additional` gallery imagery is
reported and marked `hasAdditionalArtwork`. Both reports are paginated and
CSV-capable (`?format=csv`).

The catalog report separates two different zeroes. `unknownDurationTracks`
counts **live Tracks whose preferred asset has no verified duration**;
`tracksWithoutPreferredAsset` counts live Tracks with no preferred asset at all.
A Track in the second population is not part of the first, so a reassuring zero
for unknown duration cannot hide missing assets. Fix or select the asset first;
duration follows the verified asset.

## Automatic ingestion (drop folders in, watch them appear)

Every active volume has an `auto_ingest` watcher — an ordinary scheduled job
installed automatically once and listed in Admin UI → Operations → Schedules
(kind `auto_ingest`, payload names the volume and the drop directory). Each
scan looks inside the volume's inbound drop directory (by default
`/media/inbound/incoming`) for release directories — folders
containing audio files — and queues the normal ingest job for every new or
changed folder. A drop directory that does not exist yet is created on the
first scan group-writable (mode `2770`, setgid): the API service user owns
it, and members of the storage group keep write access, so the operator can
always drop folders in. If your drop folder is owned by another user (for
example created before this rule existed), repair it with
`chown <service-user>:<storage-group> -R` (the dev launcher does this for
its own disposable tree automatically). Nothing else is different: the same
validation, exact-duplicate merging and job diagnostics apply, and manual
ingestion stays available.

Loose audio files dropped directly in the drop root are ignored and reported in
the scan audit as `rootAudioFilesIgnored`; the scanner still descends into
release subdirectories, so one stray root-level file cannot hide the whole drop.
Use Inbound → **Why not processed?** to see the ignored root count, open review
reasons and the watcher state for a path.

Accepted source audio is recognized by extension: `aac`, `aif`/`aifc`/`aiff`,
`alac`, `ape`, `dff`, `dsf`, `flac`, `m4a`, `m4b`, `mka`, `mp3`, `oga`, `ogg`,
`opus`, `wav`, `wma` and `wv`. An existing MP3 is preserved; every other accepted
source is verified and converted to MP3 320 kbps CBR at 48 kHz before publication,
so AIFF PCM, ALAC, APE, DSD (DSF/DFF), WavPack, WMA and the other sources are
playable without keeping a second copy in their original encoding. AIFF PCM,
ALAC, APE, WMA Lossless, DSD and WavPack are treated as lossless sources for
preferred-audio comparison; WMA v1/v2/Pro, AAC, Vorbis and Opus are lossy.
Multichannel sources are downmixed to stereo. M4B and MKA are treated as one
audio track: the first audio stream is converted and audiobook chapters are not
preserved. `.alac` means ALAC inside an MP4/M4A container; WMA Voice is not
accepted as music. `.tta` and formats outside this list are skipped without an
ingest attempt; convert or re-rip them if the release must be catalogued.
Video containers, including VOB, are not source audio and are never converted;
they follow the video policy below.
A single-file CUE sheet over the release's only lossless audio image is split
automatically by the native Rust ingestion pipeline (not by a Python script)
during ingestion (ADR-0090): each CUE `TRACK` becomes a Track cut
at `INDEX 01` boundaries and normalized to the stored MP3 profile with per-track
tags. Missing required metadata is completed from local evidence in precedence
order CUE, JSON sidecar, NFO, embedded tags, then M3U/rip-log/quality-text/NFO
tracklist/filename/directory/ancestor fallbacks. Filenames with a leading track
number (`01 - O Sol.flac`, `02. Waiting For The Band.mp3`), trailing numbered
`Artist - Album - 01 Title`, and dotted `076 .Artist. Title` schemes supply
Track position/title; known-Artist leading/trailing affixes are stripped when
they match local evidence. Directory names starting with a valid year
(`1973 The Tin Man Was A Dreamer`) or using `(YYYY, Label)`, `{YYYY}`, dotted
years, `Artist - YYYY - Album` and `YYYY - Album` supply low-confidence release
years/titles; structural `CDn`/`Disc n`/`Scans`/`Artwork` directories use the
album ancestor and path-based disc number. `VA`/`V.A.`/`Various Artists`/
`QOBUZ.VA.` map to the reserved Various Artists identity. M3U/M3U8 playlists are
aggregated across the root and support `#EXTINF`, `#EXTALB`/`#ALBUM`,
`#PLAYLIST`, `#EXTART`/`#ARTIST`, `#EXTDATE`/`#DATE` and `#EXTYEAR`/`#YEAR`.
EAC/XLD/EZ-CD logs (UTF-8/UTF-16), plain-text NFO tracklists and DR/quality text
logs supply low-confidence Artist/album/tracklist evidence; `.accurip` remains
validation-only. Typographic quote/dash/whitespace/case differences do not cause
false conflicts, embedded release-date aliases are recognized, and `;`-separated
multi-artist tags supply performer candidates. An unparseable embedded tag date
does not block a valid directory year, while conflicting valid years still open
review. Malformed/unfamiliar JSON or logs are ignored and SFV never invents
metadata. Missing or non-increasing `INDEX 01` values and a lossy/MP3
single-file image enter review instead of guessing or re-encoding. No operator
pre-processing command is required.

An open review whose source file has not existed for seven days is closed
automatically as rejected, with the note `source no longer exists; closed
automatically` and an audit row (`review.reaped_unresolvable`); the daily cleanup
job does this, bounded to 500 paths per run (ADR-0083). The review row and its
reason are kept, reviews whose evidence still exists are untouched, and only an
unambiguous not-found closes a case — an unreadable mount never clears the queue.

A canonical Track is placed in a Release at most once (ADR-0080). When a source
file resolves to a Track the Release already contains — at any position — the
existing duplicate decision runs: better audio replaces the preferred asset, and
otherwise the incumbent is kept and the losing file is quarantined. The duplicate
placement itself is not created.

Audiobooks and radio plays are not music and never enter the catalog
(ADR-0079). The `m4b` container is not an accepted source, and a release is
skipped when its release title, track title or genre tag marks spoken word
(`Unabridged`, `Abook`, `Hörspiel`, `Hörbuch`, `Radio Play`, `Radio Drama`,
`Spoken Word`, genre `Speech`/`Audiobook`/`Podcast`). Excluded content is
kept in the drop by default and audited as `ingest.spoken_word_skipped`; an
installation that wants those files removed sets `MELODEE_SPOKEN_WORD_DELETE=true`
and they are deleted with an `ingest.excluded_source_removed` audit row
(ADR-0084). Either way no review is opened. Duration is never used to decide
this, so long-form music (DJ mixes, ambient albums) is unaffected.

A drop directory resolves to one of three outcomes (ADR-0084): music and images
ingested and the directory removed; junk or excluded content deleted and the
emptied directory removed; or a directory holding only video left untouched (video
files and video-related files, no music — outside Melodee's scope). Known
downloader residue dotfiles (`.DS_Store`, `.resume`, `.partial`, `.crdownload`,
`.parts`, `.aria2`, `.stfolder`, `*.provenance.json`) no longer fail the janitor's
hidden-content check; every other hidden entry still fails closed.

A source track that cannot be used at all is removed rather than queued for
review (ADR-0078): audio that does not decode, a format outside the accepted
list, a converter that failed terminally, and a zero-byte file are deleted from
the drop, and each removal writes an `ingest.junk_source_removed` audit row with
the reason and path. Decode verification inspects the audio stream only, so
damaged embedded cover art does not condemn a playable track. Everything else —
missing metadata, identity conflicts, title rules — still opens a review case for
an operator decision.

Video handling is enabled by default. A watched folder that contains video files
but no music anywhere beneath it is ignored entirely: it is not queued and its
files are not deleted. A folder that is a release candidate (it contains music)
has every non-hidden regular video file beneath it deleted before ingestion, and
the video extensions are `3g2`, `3gp`, `avi`, `divx`, `flv`, `m2ts`, `m4v`,
`mkv`, `mov`, `mp4`, `mpeg`, `mpg`, `ogv`, `ts`, `vob`, `webm`, `wmv` and
`xvid`. Audio, artwork, cue sheets and other sidecars are never deleted by this
policy. Set `MELODEE_AUTO_INGEST_DELETE_VIDEOS=false` to leave videos in place.
A deletion failure keeps that folder unqueued for the scan and records
`videoDeleteFailed`/`videoDeleteReason`; the next scan retries. This pre-ingest
cleanup is a narrow exception to the usual "commit before delete" rule and does
not apply to manual ingestion.

A folder leaves the drop after its ingestion is complete: once the ingest job
has committed one Track for every audio file in the folder, the next scan
moves the folder out of the drop and deletes it. A folder whose ingest
reported a review case, a rejected file or a partial publication stays in the
drop for the operator. The service user must be able to write the copied
folder tree (`umask 002` when copying, `chmod -R g+rwX` with the storage
group, or an equivalent default ACL); the dev launcher repairs
`dev/data/inbound/incoming` when it starts. A folder the service user
cannot write stays in the drop and the scan records `consumeFailed` with
`consumeReason=job.source.permission`; it is never partially deleted. A folder
that moves successfully but whose contents cannot be deleted waits in the
hidden `incoming/.consumed/` area and is purged on later scans. When a nested
release is consumed, any ancestor folders left holding no audio or video
(only artwork, sidecars or other residue) are consumed with it, so a
multi-disc release leaves nothing behind; the walk stops at the first ancestor
that still holds media, and the drop directory itself is never removed,
because other pending releases may live directly inside it.

- Control: the watcher honours the standard schedule surface. `paused` stops
  automatic scans, rescheduling changes the cadence (default one minute),
  `POST /api/v1/admin/job-schedules/run-due` scans immediately, and retiring
  the watcher is a durable opt-out that is never silently recreated.
- Drop discipline: copy whole album folders (files plus optional cover). A
  folder is picked up once its files are visible; a partially copied folder
  whose files are still growing will be re-detected on the next scan, but to
  avoid ingesting a half-copy prefer `mv` of a completed folder into the drop
  directory. Hidden folders and symlinks are ignored.
- Troubleshooting: each scan writes an `ingest.auto.scan` audit entry
  (`candidates/enqueued/skipped/removed/deferred/consumeFailed/consumeReason/purged/ancestorsRemoved/ancestorsDeferred/pruneFailed/pruneReason/emptyDirsRemoved`).
  Truly empty directories under the drop are removed bottom-up during the scan,
  bounded per run and fail-closed (ADR-0091); the drop root, hidden entries and
  non-empty parents are never removed.
  A folder that never appears is usually outside the drop directory, missing
  audio files, or already ingested with unchanged contents — check
  `auto_ingest_album_state`, then the child ingest job shown in Admin UI →
  Operations → Jobs. `deferred` means the folder moved but its contents are
  being purged later; `consumeFailed` with `consumeReason=job.source.permission`
  means the service user cannot write the copied tree. Fix the copy workflow or
  permissions and the next scan retries.

## Automatic single-file CUE + image album ingestion

Single-file CUE + lossless image albums are handled by normal ingestion
(ADR-0090); there is no manual pre-processing command. The source directory is
validated as one CUE sheet whose `TRACK` entries share the release's only audio
image; every `INDEX 01` becomes a segment boundary and every CUE `TRACK`
becomes a published Track normalized to MP3 320 kbps CBR at 48 kHz stereo with
per-track tags. The original image and CUE remain the source custody until the
watcher has confirmed every segment Track committed, then the release directory
is consumed like any other fully ingested release.

Missing metadata is completed from CUE, JSON sidecar, NFO, embedded tags,
M3U playlists, EAC/XLD `.log`, plain-text NFO/DR/quality tracklists, filenames
and structured directory/ancestor names, in that fallback order after strong
evidence. M3U aliases (`#ALBUM`, `#ARTIST`, `#DATE`, `#YEAR`) and all playlists
are used; known-Artist affixes are stripped only on matches. Leading-number
filenames (`01 - O Sol.flac`, `02. Waiting For The Band.mp3`), trailing
`Artist - Album - 01 Title` and dotted `076 .Artist. Title` schemes supply
position/title. Directory names handle leading/brace/bracketed-label/dotted
years (`1973 Title`, `{1990}`, `(2026, Label)`), `Artist - YYYY - Album`,
`CDn`/`Disc n` disc inference and reversed parent-matched `Title - Artist`
nested folders; VA markers map to Various Artists. Embedded release-date
aliases and `;`-separated multi-artist tags are supported, and typographic
punctuation differences are not treated as conflicts. JSON/logs are bounded and
malformed/unfamiliar ones are ignored; SFV/ACCURIP never invent tags. A release whose required fields or CUE boundaries cannot be
established still opens a review case and stays in the drop.

## Drop cleanup (drop janitor)

Every automatic-ingest child writes a hidden `.melodee-processed.json` receipt
into a directory it fully processed. The receipt records the directory content
signature, the ingest job, a per-file digest and disposition, a timestamp and the
API version; it is hidden, so it never changes the watcher signature or the
quiescence state. The receipt is the janitor's authorization signal, confirmed by
a catalog digest cross-check. A receipt is best-effort and never fails ingestion.

Every active volume also has a `drop_janitor` schedule (an ordinary scheduled job,
kind `drop_janitor`, default one hour, one running instance). Each bounded cycle
classifies every directory in the inbound drop:

- **reclaim** — a matching receipt plus resolved catalog digests, or ledger-verified
  residue (every audio digest committed) from before receipts shipped;
- **invalidate** — a receipt exists but the directory changed; the receipt is moved
  aside and the directory is treated as an ordinary candidate;
- **fail closed** — a corrupt receipt or an unresolved digest: reported, never deleted;
- **empty** — a truly empty, quiescent directory;
- **held incomplete** — downloader provenance, `source.incomplete`, or a
  queued/running job references it; reported with age and reason;
- **report only** — non-media that was never ingested (PDFs, documents, `.resume`), and
  policies the janitor does not recognize.

**Which directory is scanned.** The janitor follows the volume's auto-ingest
watcher: it scans the `dropDirectory` the watcher payload names, or `incoming`
when the watcher omits it (ADR-0081). It never assumes a hardcoded default. A
janitor schedule that pins a directory which no longer exists is repointed once
to the watcher's directory and audited as `ingest.janitor.repoint`; a configured
directory that exists is never overwritten. Omitting `--drop-directory` on the
CLI leaves the choice to the server, so it always matches the watcher.

Reclamation reuses the same rename-into-`.consumed`-then-purge mechanism as the
watcher; there is no second deletion path. Before reclaiming a residue directory
the janitor runs the ADR-0066 artist-artwork harvest over its imagery, never
replacing owner-set artwork. The drop root, storage-volume marker directories,
visible symlinks, hidden content and video-only directories are never touched.

**Rollout.** The janitor is report-only by default and deletes nothing. Review the
dry-run report first:

```sh
melodee admin drop-janitor --volume <volume-id>      # trigger + print the report
melodee admin drop-janitor --volume <volume-id> --latest
```

The first run observes and records signatures; a second run classifies them as
quiescent and names exactly what enforce mode would do. Only the owner enables
`MELODEE_DROP_JANITOR_ENFORCE=true` after reviewing that report. An `--enforce`
CLI request is additionally confirmed with `--yes` and still requires the server
switch. Every run writes an `ingest.janitor` operations-audit summary and
per-directory entries; the bounded dry-run report is stored as a report snapshot
(kind `drop_janitor`) and remains visible through the existing report-snapshot
endpoints.

A janitor cycle is bounded (directories, entries and content-hash bytes); a drop
larger than one cycle drains fairly across successive cycles, and the dry-run
report records `truncated` and `nextCursor`.

## Notifications and SMTP

Provider settings live in `config/api.env` (mode 0600) and reach only the API
container. Validate with a synthetic event:

- SMTP: request a magic link to a controlled mailbox and confirm delivery. In
  development, Mailpit at `http://127.0.0.1:8025` receives mail; the release
  installation has no Mailpit.
- Telegram: set `MELODEE_TELEGRAM_BOT_TOKEN`, `MELODEE_TELEGRAM_CHAT_ID` and a
  low `MELODEE_TELEGRAM_MIN_SEVERITY` for the test, then trigger a synthetic job
  failure. Remove or restore the test severity afterwards.
- A misconfigured provider fails configuration or delivery; it never leaks the
  secret in an HTTP response or a log line. Do not paste the token into a
  ticket. Rotate it if exposed.

`scripts/system.py` validates the provider file; core runtime overrides and
`MELODEE_ALLOW_TEST_CREDENTIALS`/`MELODEE_TEST_*` are refused.

### Authentication mail diagnostics

Public sign-in and recovery responses stay generic; they never reveal whether an
address exists or whether delivery succeeded. An operator holding the
`admin_accounts` capability can read bounded, redacted delivery health:

```sh
curl --cookie "$SESSION_COOKIE" --header "X-CSRF-Token: $CSRF" \
  https://melodee.example/api/v1/admin/auth/mail-diagnostics
```

The response reports `configured`, `state` (`unconfigured`, `unknown`, `healthy`
or `degraded`), `degraded`, `stale`, the last success/failure timestamps and a
stable reason code such as `mail.timeout`, `mail.refused` or `mail.tls`. One state
row is kept; recipient addresses, one-time links, tokens and relay credentials are
never stored or returned. A successful delivery clears `degraded` and records a
fresh success timestamp, while the earlier failure remains for context; a failure
older than the advertised `staleAfterMs` is reported as stale. Use the reason
code with `docker compose logs api` and the SMTP settings to correct the relay,
then request a new sign-in link to re-test.

### Retiring an authentication contact

A signed-in user can retire one of their own email contacts with
`DELETE /api/v1/auth/contacts/{contact_id}`. The API requires a recent
interactive authentication, returns 404 for another account's contact and 409
`last_usable_path` when the contact is the only remaining verified email,
linked identity or passkey. Pending sign-in, recovery and verification links for
the retired address stop working in the same transaction, and the retired row is
hidden from the contact list. The address stays reserved to the same account and
can be re-enrolled with a fresh verification.

## In-app notifications and security events

Administrator accounts receive an **in-app warning** notification subscription by
default at bootstrap, invitation and migration `0102`. It is a default, not a
policy lock: an administrator can disable it or raise the threshold in
Notification Preferences. The header bell shows the unread count.

Security-relevant authentication events publish to the inbox: replay detection
and recovery at `critical`; revocation, session revocation, identity
link/unlink, contact retirement and every non-success outcome at `warning`.
Capability changes are also published. Routine successful sign-ins are
deliberately not notified, and summaries never include a token, contact address
or credential.
SMTP and Telegram remain opt-in delivery channels in addition to the inbox.

## Now Playing presence

Admin UI → Now Playing (and the listener profile's device list) reports bounded
operational presence, **not** a play fact. `listening_event` and `POST /plays`
remain the authoritative qualified-listening records; a native stream request or
a protocol now-playing notification refreshes presence and never records a play.

Rows are one per account/device, identify the protocol as `native_api`,
`opensubsonic` or `jellyfin`, and are returned as `playing` only while the
remaining verified duration plus a two-minute grace window has not elapsed
(paused rows are not returned). An authenticated native stream refreshes
presence; an OpenSubsonic `scrobble` with `submission=false` (common falsey
spellings and form-encoded bodies are accepted) and Jellyfin start/progress
requests refresh it, while a completed scrobble or Jellyfin stop clears it. A
Track whose preferred asset has no verified duration is still shown for the
grace window after the last observation, with the duration labelled unavailable.
Presence is overwritten by the next playback on that device and is never
retained as listening history.

## Public listener profiles

An account owner can opt in to an anonymously readable profile at
`/user/<profile-key>` or `/user/<verified-email>` (ADR-0095). The edge routes
`/user/` to the Auth UI and `/api/v1/public/profiles/` to the API with the
per-source `melodee_profiles` rate limit. Unknown, private and disabled accounts
return the same `404`. The edge access log records only the `profile` route
class, and the API access log redacts the profile identifier, so email addresses
and profile keys do not enter logs. An email URL still contains the address and
must be shared deliberately; the page remains `noindex`.

Owners control visibility, display name, tagline, displayed verified email,
displayed website URL and avatar through
`GET/PATCH /api/v1/profile/settings`, `POST/DELETE /api/v1/profile/avatar` and the
profile settings response. The public page is read-only and makes no session or
capability request. The Admin UI does not provide a profile-editing form; a
user-facing profile editor calls the API. See
[public listener profiles](/components/melodee-api/public-profiles/).

## TLS, private CA and renewal

The edge serves one hostname with an operator-provided chain/key. Automated ACME
is not included; manual TLS is a valid supported option.

- The edge binds `MELODEE_BIND_IP:443` (loopback by default). Restrict a LAN bind
  with a host firewall; public exposure needs the separate security review.
- The private key is read-only in the proxy and must not be group/world
  accessible on the host.
- If clients use a private CA, distribute that CA to the clients. The bundled
  CLI accepts a read-only host PEM bundle via `MELODEE_CA_FILE` /
  `MELODEE_CA_BUNDLE`; certificate and hostname verification stay enabled.
- The dev stack uses a generated private CA and installs it into the browser NSS
  store; that trust step is development-only and is never part of release
  guidance.

### Replace or renew a certificate

1. Place the new chain and key at the same `MELODEE_TLS_PATH` names.
2. Validate that the chain matches the key and covers `MELODEE_HOSTNAME`
   (`openssl x509 -noout -modulus`/`-subject`/`-ext subjectAltName`).
3. Reload the edge: `docker compose up -d --force-recreate proxy` (or
   `docker compose restart proxy`). Only the proxy needs the reload; the API
   does not read the certificate.
4. Verify with `python3 scripts/system.py smoke` and from a client that trusts
   the new chain (including expiry notifications).

Never disable TLS verification or serve the private key to a browser.

## Secrets

- `.env`, `config/api.env`, TLS keys, API state and recovery points are private
  (0600/0700).
- Do not put secrets in Git, image arguments, Compose labels, screenshots, logs
  or support tickets.
- The API currently takes secret-bearing environment variables; host and Docker
  administrators can read them. Protect the Docker socket and backups.
- Rotating a bundled database password requires a coordinated PostgreSQL role
  update and `.env` change; coordinate it with a recovery point.
- Rotating an external credential is an owner PostgreSQL operation. Update the
  private `.env` URL and run `python3 scripts/system.py preflight --candidate`
  before restarting; never pass the URL on a command line or paste it into a
  ticket.

## System Doctor and read-only configuration

Admin UI → System → Doctor is a read-only, bounded report. Checks cover version
and contract, database connectivity and pool, the migration ledger, database
clock skew, per-volume storage reachability, job health, a live SMTP handshake
(when configured), provider circuits, compatibility credentials and
configuration warnings. Each check returns `ok`, `warn`, `fail` or
`not_configured` with an actionable remediation. The report never mutates
configuration, restarts a service or returns a secret, connection string or
contact address.

Admin UI → System → Configuration is the matching read-only view of the
effective process environment. Non-secret values are shown, secrets are reported
only as configured or absent, and `restartRequired` is true: configuration is
environment-only, so edit `.env` or `config/api.env` and restart the API to apply
a change. Neither page is an editor.

## Capacity and maintenance

Monitor disk headroom for PostgreSQL, the library/artwork volume and backups.
A database dump can be several times the live database size during creation.
Backups and restore rehearsals are operational requirements; see
[backup and recovery](backup-restore.md). Upgrade windows and measured
large-table migration limits are in [upgrades](upgrades.md).

Do not run multiple API replicas, publish extra ports or switch to an external
proxy without a separately qualified configuration. Bundled PostgreSQL major
changes are not automated; external server major upgrades remain the database
owner's responsibility and must keep the API and schema compatible.

## Duplicate Artist reduction and Artist Relationships (ADR-0063)

Melodee separates **identity-equivalent duplicate Artists** from **factual
Artist-to-Artist relationships** (backing bands, band membership, side projects,
and collaborations): distinct musical entities keep independent canonical IDs,
discographies, artwork, metadata and listener state.

### Administrative Artist merge (ADR-0074)

Admin UI → Artist → Merge performs a **one-way** merge in one transaction.
Choose the target Artist, then map **every** live source Release explicitly to a
target Release or to a plain Artist move; title/year suggestions are guidance,
not an automatic decision. The target Release wins preserved fields.
Same-title, same-position Tracks are consolidated by preferred-audio quality (a
strictly better source asset wins, a tie goes to the target) and the losing
Track is retired; a different title at an occupied position is appended as an
addition after the highest occupied position on that disc. Credits, aliases,
external IDs, artwork, listener state and relationships move with target
precedence. The source Artist and absorbed Releases are **hard-deleted without a
redirect**; the source display name remains searchable as a historical alias on
the target, and a saved mapping report with counts and per-Release outcomes is
available under Library → Artist merges
(`GET /api/v1/admin/artist-merges`). The merge is audited.

This is distinct from the **direct-DB duplicate-Artist script** described below:
that script retires the losing Artist and records an `artist_redirect` so old
links resolve, while the administrative merge deliberately creates no redirect
and moves the identity into the target.

- **Read-only diagnostic pass** (safe to run while ingestion is active; uses a
  `REPEATABLE READ READ ONLY` transaction):
  ```sh
  python3 scripts/ops/detect-duplicate-artists.py --dsn "$DATABASE_URL" --out-dir ./artist-reports
  ```
  Emits `duplicate-artists-plan.csv` (with a SHA-256 digest), `duplicate-artists-summary.md`,
  `related-artists-candidates.csv` (unverified factual relationship candidates),
  `compound-artist-credit-candidates.csv` (diagnostic only), `orphans.csv`
  (diagnostic only), and `release-attribution-candidates.csv` (diagnostic only).
- **Transactional Artist merge (direct-DB duplicate-Artist script; distinct from
  the administrative merge above)** (dry-run by default; requires a maintenance
  window with ingestion paused and an exact `--approved-plan-sha256`):
  ```sh
  python3 scripts/ops/merge-duplicate-artists.py --dsn "$DATABASE_URL" --plan ./artist-reports/duplicate-artists-plan.csv
  python3 scripts/ops/merge-duplicate-artists.py --dsn "$DATABASE_URL" --plan ./artist-reports/duplicate-artists-plan.csv \
    --apply --approved-plan-sha256 "<sha256>" --actor "<operator>"
  ```
  Re-validates all entity-distinction guards, foreign-key tables, stale-plan
  revisions, alias conflicts and field locks in one transaction, records
  `artist_redirect` + `operations_audit`, and reports any newly exposed release
  collisions for separate review via `scripts/ops/fold-duplicate-releases.sh`.
- **Reviewed relationship candidate import** (exclusively via the authenticated
  Admin API — no direct-DB bypass):
  ```sh
  python3 scripts/ops/import-artist-relationships.py \
    --csv ./artist-reports/related-artists-candidates.csv \
    --base-url https://melodee.example --token "$ADMIN_TOKEN" [--apply]
  ```
  Only rows with `review_disposition` set to `IMPORT_UNVERIFIED` or
  `IMPORT_VERIFIED` are submitted; Phase 1 redirects are resolved via the API
  and repeated runs are idempotent.

## Development topology

```sh
./scripts/dev up          # build from this repository; loopback HTTPS :8443
./scripts/dev verify      # integrated product checks
./scripts/dev stop        # keep data and volumes
./scripts/dev reset --yes # DESTRUCTIVE: delete only ./dev state
```

Mailpit, generated test fixtures, the private dev CA and the `melodee-dev`
project are development-only. `./scripts/dev` refuses to delete state without
`--yes` and never touches a release project. Isolated qualification stacks add
their own project, ports and paths; they do not share `./dev`.
