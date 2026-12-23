---
id: ADR-0104
title: "Optional local MusicBrainz PostgreSQL mirror for metadata, artwork and operator lookup"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - distribution
categories:
  - metadata
  - artwork
  - ingestion
  - background-processing
  - data-and-storage
  - operations
summary: "Melodee may optionally import MetaBrainz full-export and Cover Art Archive dumps into a separate, non-backed-up PostgreSQL database on the existing PostgreSQL server to power sub-millisecond local MusicBrainz lookups, Artist/Release ID selection, ingestion metadata enrichment and Cover Art Archive discovery."
date_recorded: "2026-12-22"
date_proposed: "2026-12-22"
date_accepted: "2026-12-22"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instructions in the 2026-12-22 session approving the local PostgreSQL MusicBrainz mirror plan: separate non-backed-up database on the same PostgreSQL server, delete downloaded archives after successful import, dedicated MusicBrainz Database status/reimport page, Artist 'Find MusicBrainz ID' modal, and ingestion metadata enrichment for Artists with an accepted MusicBrainz ID."
status_authority: "Project owner"
status_reference: "The same direct owner instructions in the 2026-12-22 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0100
related_adrs:
  - ADR-0008
  - ADR-0016
  - ADR-0085
  - ADR-0090
  - ADR-0097
  - ADR-0100
  - ADR-0103
legacy_ids: []
qualification: "Accepted 2026-12-22 by direct owner instruction. Implementation and automated verification recorded in the accompanying commits."
---

# ADR 0104 — Optional local MusicBrainz PostgreSQL mirror for metadata, artwork and operator lookup

## 1. Context and problem statement

Melodee's artwork discovery (ADR-0100) and catalog curation workflows rely on
MusicBrainz identifiers (Artist MBID, Release MBID, Release Group MBID, and
Wikidata QID) to resolve Cover Art Archive covers, fanart.tv/TheAudioDB
artwork, Wikimedia Commons portraits, and accurate release metadata.

Querying the public MusicBrainz HTTP API (`musicbrainz.org/ws/2`) is strictly
rate-limited to one request per second and frequently returns `HTTP 503` global
throttling errors during multi-release artist lookups. Operators also had no
in-app way to search MusicBrainz to assign an Artist's MusicBrainz ID, nor could
ingestion enrich missing or filename-derived release dates, titles and track
titles from MusicBrainz without hitting external rate limits.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Local MusicBrainz database on the same PostgreSQL server, excluded from Melodee backups | Owner instruction 2026-12-22 | Separate logical database (`melodee_musicbrainz`) via optional `MELODEE_MUSICBRAINZ_DATABASE_URL`; `scripts/system.py db-backup` backs up only the `melodee` catalog database |
| No second database engine or extra container | `AGENTS.md` topology boundary | Runs inside the existing PostgreSQL server and `melodee-api` worker |
| Delete downloaded archives after successful import by default | Owner instruction 2026-12-22 | `MELODEE_MUSICBRAINZ_KEEP_ARCHIVES` defaults to `false`; archives are removed once `mb_live` swaps |
| Dedicated Admin UI "MusicBrainz Database" page | Owner instruction 2026-12-22 | Shows configuration, snapshot ID, last import time, counts, active sync status and trigger reimport button |
| Artist "Find MusicBrainz ID" search & select modal | Owner instruction 2026-12-22 | Pre-populates artist name, supports editable search, displays disambiguation/release counts, and saves selected MBID (and Wikidata QID when present) |
| Ingestion metadata enrichment when Artist has an accepted MusicBrainz ID | Owner instruction 2026-12-22 | Enriches missing/low-confidence release title, year, classification and track titles from `mb_live` before MQS evaluation without overwriting locks or high-confidence explicit tags |
| No binary objects in PostgreSQL | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Mirror stores only scalar metadata and CAA front-cover presence flags; images stay on Storage Volumes |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep querying only the public `musicbrainz.org` HTTP API | Zero extra disk usage | 1 req/s limit and frequent `503` throttling make bulk cover discovery and interactive search slow and unreliable | Rejected as sole path; retained as fallback |
| Embed DecentDB (`musicbrainz.ddb`) inside `melodee-api` | Single file | Introduces a second database engine and `libclang`/C++ build dependency inside the API container, violating the single-database-engine boundary | Rejected |
| Store MusicBrainz tables in a schema inside the `melodee` database | Single connection pool | Bloats `pg_dump` backups of the Melodee catalog by 15–20 GB | Rejected by owner instruction |
| Optional separate logical PostgreSQL database (`melodee_musicbrainz`) on the existing PostgreSQL server | Uses existing PostgreSQL server and `sqlx`, supports native `COPY` and `pg_trgm`, completely isolated from Melodee backups, zero overhead when disabled | Requires ~15–20 GB disk on the PostgreSQL server when enabled | Selected |

## 4. Decision

1. **Optional separate logical database.** When `MELODEE_MUSICBRAINZ_DATABASE_URL`
   is set in `config/api.env`, `melodee-api` opens a dedicated PostgreSQL pool
   to that database (e.g. `melodee_musicbrainz` on the same PostgreSQL server).
   When unset, the mirror is disabled with zero resource overhead. Melodee
   catalog backups (`scripts/system.py db-backup`) never touch
   `melodee_musicbrainz`.
2. **Streaming import with atomic schema swap.** A durable `musicbrainz_sync`
   background job resolves `LATEST` (or a pinned snapshot) from MetaBrainz
   `fullexport`, verifies `SHA256SUMS`, streams `mbdump.tar.bz2` and
   `mbdump-cover-art-archive.tar.bz2` directly through `bzip2`/`tar` into
   PostgreSQL `COPY` inside a fresh `mb_staging` schema, derives `release_date`,
   `release_group`, `artist_release`, `artist_release_group`, `release_cover`,
   `release_group_cover` and `artist_wikidata`, builds B-tree and `pg_trgm`
   indexes, and atomically swaps `mb_staging` → `mb_live` in one transaction.
   Downloaded archives are deleted after a successful swap unless
   `MELODEE_MUSICBRAINZ_KEEP_ARCHIVES=true`.
3. **Local-first artwork & identity resolution.** When `mb_live` is populated,
   `artwork_providers` resolves Artist MBIDs, Release/Release Group MBIDs,
   Wikidata QIDs and Cover Art Archive front-cover availability locally in
   sub-millisecond SQL before calling Cover Art Archive for image bytes. When
   unconfigured or empty, existing live MusicBrainz HTTP resolution remains the
   fallback.
4. **Ingestion metadata enrichment.** During ingestion, when the resolved main
   Artist already has an accepted `musicbrainz` external identifier and
   `mb_live` is populated, Melodee queries `mb_live` for an unambiguous release
   match (normalized title, disc/track count, optional duration tie-breaking)
   and fills missing or low-confidence release title, original year,
   classification and track titles while preserving higher-confidence explicit
   tags and active editorial locks.
5. **Admin API & Admin UI.** Additive `/api/v1/admin/musicbrainz/*` endpoints
   expose mirror status, manual sync trigger, fast local artist search and
   artist release listings. The Admin UI adds a dedicated **MusicBrainz
   Database** page and a **Find MusicBrainz ID** modal on Artist Detail.

## 5. Rationale

Putting the mirror in a separate logical database on the existing PostgreSQL
server eliminates MusicBrainz HTTP rate limits and `503` failures while keeping
Melodee's catalog backups small and avoiding a second database engine.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0104-C01 | The MusicBrainz mirror MUST live in a separate logical database from the Melodee catalog and MUST NOT be included in `scripts/system.py db-backup`. | V01 |
| ADR-0104-C02 | Rebuilds MUST stage into `mb_staging` and atomically swap to `mb_live`; a failed or cancelled sync MUST leave the prior `mb_live` intact. | V02 |
| ADR-0104-C03 | Downloaded snapshot archives MUST be deleted after a successful swap when `MELODEE_MUSICBRAINZ_KEEP_ARCHIVES` is false (the default). | V03 |
| ADR-0104-C04 | Ingestion enrichment MUST run only for Artists with an accepted `musicbrainz` ID and unambiguous local matches, MUST NOT overwrite active locks or higher-confidence explicit tags, and MUST record provenance. | V04 |
| ADR-0104-C05 | Admin MusicBrainz endpoints MUST be additive under `/api/v1`, capability-gated (`admin_catalog` for reads, `admin_jobs` for sync triggers) and return graceful unconfigured status when `MELODEE_MUSICBRAINZ_DATABASE_URL` is unset. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- Sub-millisecond local Artist, Release, Track, Wikidata and Cover Art Archive
  presence lookups with zero MusicBrainz rate limits.
- Fast one-click Artist MusicBrainz ID assignment in the Admin UI.
- Automatic enrichment of missing release dates, titles and track titles during
  ingestion.

### Negative consequences and risks

- Enabling the mirror consumes ~15–20 GB of PostgreSQL disk space and ~6 GB of
  temporary download space during a sync.
- Mirror data reflects the imported snapshot until the next sync.

### Compatibility and product behavior

All API additions are additive under `/api/v1`. Deployments without
`MELODEE_MUSICBRAINZ_DATABASE_URL` behave identically to before.

## 8. Security, privacy and data integrity

`MELODEE_MUSICBRAINZ_DATABASE_URL` is validated and redacted like other
provider secrets in `config/api.env`. Snapshot downloads enforce HTTPS (or
explicit test overrides), validate snapshot IDs against path traversal, and
verify SHA-256 digests from `SHA256SUMS` before reading archives.

## 9. Performance, memory and operational implications

Streaming `bzip2`/`tar` + PostgreSQL `COPY` keeps memory bounded (~100–256 MB)
and avoids unpacking multi-gigabyte archives to disk. `pg_trgm` GIN indexes keep
wildcard artist searches interactive.

## 10. Implementation, migration and recovery

An additive Melodee migration registers the `musicbrainz_sync` job kind and
schedule kind. The mirror schema itself lives exclusively in
`melodee_musicbrainz` and is recreated cleanly on every sync. Rollback is
unsetting `MELODEE_MUSICBRAINZ_DATABASE_URL` and optionally dropping
`melodee_musicbrainz`.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0104-C01 | `scripts/system.py` tests and `db-backup` inspection | Mirror DB URL is allowlisted in `config/api.env`; `db-backup` targets only `melodee` | Pending implementation |
| V02 | ADR-0104-C02 | `musicbrainz_mirror` unit/integration tests | Atomic swap replaces `mb_live`; failed staging leaves `mb_live` intact | Pending implementation |
| V03 | ADR-0104-C03 | `musicbrainz_mirror` download/cleanup tests | Archives deleted after successful swap when `keep_archives=false` | Pending implementation |
| V04 | ADR-0104-C04 | Ingestion enrichment unit tests | Unambiguous match fills missing title/year/tracks; ambiguous/locked fields untouched | Pending implementation |
| V05 | ADR-0104-C05 | Contract, capability and Admin UI tests | Additive `/api/v1/admin/musicbrainz/*` endpoints enforce capabilities and work when unconfigured | Pending implementation |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0100](0100-artwork-discovery-and-replacement.md) | Adds local PostgreSQL MusicBrainz mirror as a fast identity and CAA-presence source |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects in PostgreSQL |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive `/api/v1` endpoints |
| Related | [ADR-0085](0085-robust-release-year-discovery.md) | Release year evidence hierarchy |
| Related | [ADR-0103](0103-bounded-revalidated-redirects-for-manual-artwork-url-fetch.md) | Cover Art Archive redirect fetching |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-22 | Proposed & Accepted | Project owner | Direct owner approval of the local PostgreSQL MusicBrainz mirror plan including ingestion enrichment, dedicated MusicBrainz Database page, archive deletion after import, and Artist Find MusicBrainz ID modal |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. No outstanding decisions remain.
