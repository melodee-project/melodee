# Changelog

This file records release history. The published baseline is `1.8.0` (tag
`v1.8.0`); `1.21.0` is the current release over `1.20.2`.
Earlier entries are retained as development-era
engineering history against the versions that were actually used. They are not
supported public API releases. Release policy: [ADR-0016](../design/ADR/0016-ecosystem-versioning.md).

## [Unreleased]

## 1.21.0

### Fixed

- Preserved inferred `Various Artists` main Artist through `melodee_metadata::resolve` and `apply_shared_resolution()` in `api/src/ingest/source.rs` when multi-artist compilations omit `ALBUM_ARTIST` (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Delegated `api/src/ingest/metadata/equivalence.rs` to `melodee_metadata::equivalence` with unified edition/catalog-number stripping, harmless punctuation/conjunction normalization, CUE `FILE` stem matching (`.wav` → `.flac`/`.mp3`/`.wv` and ASCII-stem matching for single-file accented CUEs), and unescaped inner quotes in CUE `TITLE`/`PERFORMER` (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Improved legacy single-byte decoding in `melodee_metadata::decode` for CP1252/Latin-1 CUE sheets with standalone lowercase accented tokens (`è`), and bumped `INBOUND_SOURCE_REVISION` to `3` (`ADR-0094`, `ADR-0097`).
- Updated `auto_match_references_in_tx` and `reference_candidates` in `api/src/store/curation_collection.rs` to fall back from absent `mb_artist_id` external IDs to Artist/`artist_alias` matching (while preserving strict `mb_release_group_id` non-conflict checks), match `release.canonical_title_key` and `release_alias.name_key` via `melodee_canonical_release_key` and typographic quote/dash normalization, and fall back to a single unambiguous year-agnostic primary-title Release when an exact `original_year` query returns no matches (`ADR-0058`, `ADR-0062`, `ADR-0098`, `ADR-0106`).

### Added

- Added additive administrative Artist alias list, update, and delete endpoints (`GET /api/v1/admin/artists/{artist_id}/aliases`, `PATCH /api/v1/admin/artists/{artist_id}/aliases/{alias_id}`, `DELETE /api/v1/admin/artists/{artist_id}/aliases/{alias_id}`) and `AdminArtistAlias` / `AdminArtistAliasPage` schemas backed by `0128_artist_alias_public_id.sql` (`ADR-0016`, `ADR-0098`).
- Added vinyl side+track parsing (`A1`–`L99` in `api/src/media/tags.rs` and `api/src/ingest/metadata/filename.rs`, plus sibling-backed bare side `A` promotion) mapped deterministically to sequential Track positions in `api/src/ingest/source.rs` (`ADR-0090`, `ADR-0094`).
- Added multi-image CUE segment splitting (`plan_cue_image_split`) for releases with 2+ LP side images governed by a single CUE sheet, enforcing strictly increasing `INDEX 01` frames per `FILE` and matching `expected_committed_tracks` (`ADR-0090`).

## 1.20.2

### Changed

- Product-aligned patch release (`ADR-0045`) advancing the API version from `1.20.1` to `1.20.2` to accompany Admin UI (`2026.12.16`) and CLI (`2026.12.15`) updates, with the OpenAPI release metadata updated for `1.20.2` and zero changes to `/api/v1` operations or schemas (`ADR-0016`).

## 1.20.1

### Added

- Updated `POST /api/v1/admin/curation-references/{reference_id}/confirm-candidate` (`confirm_reference_candidate`) to automatically insert a `curation`-scoped `artist_alias` and/or `release_alias` when the Curation reference's Artist or Release title differs from the linked catalog Artist name or Release title and no matching alias already exists (`ADR-0098`, `ADR-0106`, `ADR-0109`).

### Fixed

- Updated `auto_match_references_in_tx` so Curation import publication and reconciliation resolve unambiguous catalog matches using both `artist_alias` and `release_alias` in addition to canonical Artist names and Release titles, including year-less references (`original_year IS NULL`) when a single non-retired Artist and single non-retired Release match (`ADR-0098`, `ADR-0106`, `ADR-0107`).
- Fixed `GET /api/v1/admin/curations/{curation_id}/entries?tab=inLibrary` filtering against `status = "inLibrary"` instead of `"in_library"`, updated `PATCH /api/v1/admin/curations/{curation_id}` to treat empty `weight` strings as omitted rather than rejecting with `invalid_weight`, and preserved explicit import `title` values when creating JSON imports or republishing over placeholder `"Imported Curation"` titles (`ADR-0107`, `ADR-0109`).

## 1.20.0

### Added

- Added `curation` artwork owner support across `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}`, `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch`, `GET /api/v1/artworks/{owner_kind}/{owner_id}`, and `GET /api/v1/admin/artworks?ownerKind=curation` (`ADR-0106`, `ADR-0109`).
- Added optional `refreshScheduleId` to Curation source create/update so an operator can bind a `curation_refresh_check` schedule to a source and clear it with an empty value (`ADR-0107`).
- Added administrative Acclaim reports (`global` and selected-cohort scoring, boundary ties), reference explanations, Release/Artist/reference membership cards, overview/completion/appearances/by-Artist/missing-Artist/decade-genre/overlap/source/progress reports, saved report views, deterministic acquisition-budget planning and previewed/enqueued reconciliation and recalculation (`ADR-0106`–`ADR-0109`).
- Added additive Curation schema migrations (`0124`, `0125`, `0126`), including the maintained `curation_missing_summary` aggregate, Curation source/import/reference/policy/edition administration, deterministic entry pages, consolidated missing-Releases JSON paging (`limit`/`offset`, `occurrences`, `editionIds`) with streaming four-column CSV export, and the bounded public-document fetch policy (`MELODEE_CURATION_FETCH_*`). Acclaim arithmetic uses exact 256-bit integer micro-point math (`ADR-0106`–`ADR-0109`).
- Registered `curation_import`, `curation_reconcile` and `curation_refresh_check` durable jobs, synchronous `curation_catalog_link` repointing during Release merge, collection reconciliation watermarking, discovery-only reference candidate review (`confirm-candidate`/`reject-candidate`), ignored-excluded adjusted completion, and Curation capability/scope authorization (`ADR-0106`–`ADR-0109`).
- Added reviewable Curation import support for CSV, TSV, JSON, Markdown, static HTML and in-memory XLSX parsing with bounded diagnostics, plus scheduled refresh and trusted-refresh thresholds (`ADR-0107`).

### Changed

- Removed the five-minute recent-authentication step-up gate (`require_recent` and `requires_recent_auth`) across all API endpoints while retaining active interactive-session enforcement (`403 forbidden` for automation tokens on interactive-only routes), CSRF/same-origin checks, and capabilities (`ADR-0110`, superseding `ADR-0102`).

### Fixed

- Added migration `0127_media_asset_digest_lookup` (`media_asset_digest_lookup_idx (digest_algorithm, content_digest)`) and rewrote `catalog::digest_owners` and `catalog::asset_facts_by_digest` with `UNION` CTEs so both published and source digest lookups use index scans instead of scanning `media_asset` (`ADR-0057`).
- Fixed `POST /api/v1/admin/curation-imports` so `inputKind: "json"` works without supplying redundant outer `metadata`, and added upfront `validate_import_metadata` checks in staging/publish to return HTTP 422 (`invalid_input`) instead of PostgreSQL CHECK constraint errors (`ADR-0106`, `ADR-0107`, `ADR-0109`).
- Enabled `image/webp` across all remaining image upload and URL fetch paths, including manual artwork URL fetch (`POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch`), automated provider artwork URL fetches (`fetch_for_provider`, `artwork_providers`, `artwork_manager`, `musicbrainz`), and account avatars (`prepare_avatar`, `/api/v1/profile/avatar`, `/api/v1/admin/accounts/{account_id}/avatar`, `/api/v1/public/profiles/{identifier}/avatar`) (`ADR-0049`, `ADR-0096`, `ADR-0100`).
- Fixed `ImportMetadata.extensions` (and `PortableCuration.extensions`) serialization to omit unset `None` values rather than emitting `null`, matching the pinned `CurationMetadata` OpenAPI contract (`ADR-0109`).
- Improved Curation delimited and Paste Text parsing (`parse_delimited`, `parse_paste`) to auto-detect `,`, `\t`, `|`, and `;` delimiters, recognize `Album`/`Band`/`Performer` header aliases, reject unrecognized headers or header-only files with actionable hints, and include offending cell values in row diagnostics (`ADR-0107`, `ADR-0109`).
- Fixed Curation membership cards so active memberships are not marked historical while archived or older-edition memberships carry the historical label (`ADR-0106`).
- Fixed `GET /api/v1/admin/reports/acclaim` to honor `limit` when `includeBoundaryTies` is false and aligned global tie-breaking to use contributing scoring Curation count (`scoring_count`) descending (`ADR-0106`, `ADR-0108`, `ADR-0109`).
- Improved public document fetches to try all validated DNS addresses while validating every hop and surfacing HTTP client timeouts with documented error semantics (`ADR-0106`, `ADR-0107`, `ADR-0108`).
- Normalized defined Windows-1252 C1 bytes (`0x80`–`0x9F`, leaving undefined
  C1 positions unchanged) in `api/src/media/tags.rs` so mislabeled
  ISO-8859-1 ID3v2 tags decode curly punctuation cleanly instead of failing
  `DisplayText::parse` (`ADR-0090`).
- Updated `melodee_metadata::decode` plausibility scoring and legacy code-page
  selection so single accented Latin words in CP1252 `.cue`/text sidecars no
  longer fail as `AmbiguousLegacy` (`ADR-0097`).

## 1.19.0

### Fixed

- Fixed EAC "gaps appended" `.cue` track-to-file binding in `CueParser`, made
  unreadable/unsafe `.m3u`/`.m3u8` playlists non-fatal in `source::describe`,
  added `select_cue_sheet` for multi-CUE releases, treated trailing 4-digit
  years and numeric hyphenated catalog numbers (`2138-2`) as equivalent title
  markers in `MetadataEquivalence`, raised `AUTO_INGEST_MAX_DEPTH` to `6`, and
  bumped `INBOUND_SOURCE_REVISION` to `2` (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Updated `GET /api/v1/tracks/random` (`seeded_random_tracks` and
  `random_tracks` in `api/src/store/listener.rs`) to deduplicate canonical
  songs by `(primary_artist_id, canonical_title_key)` (`ADR-0061`) and
  de-clump primary artists and releases across both seeded stratified paging
  (bumping the opaque cursor payload version to `2` in
  `api/src/http/api/catalog.rs`) and unseeded bounded random selection
  (`ADR-0105`).

### Added

- Added `GET /api/v1/admin/reports/highlights` (`adminReportHighlights`,
  `admin_reports` / `reporting.read`) returning catalog records (Artist with
  most Releases/Tracks, Release with most Tracks, Longest Release/Track,
  Oldest/Newest Release) and qualified-play leaders (Most Played Artist,
  Release, and Track; `ADR-0014`, `ADR-0016`).
- Tightened `AudiobookClassifier::is_excluded_directory` so `part` matches only
  digit-numbered audiobook parts (`-part01`, `part 01`) and does not falsely
  exclude music releases with Roman-numeral `Part I`..`Part V` track titles.
- Fixed single-file CUE image ingest in `source.rs` so container-level embedded
  track tags (`TITLE`, `ARTIST`, `TRACKNUMBER`) are not emitted as competing
  per-track or release-artist claims against split CUE segments, and recognized
  `"Various"` in `is_various_marker`.
- Updated `MetadataEquivalence` and `DirectoryNameParser` to strip trailing
  catalog-number, region, and edition markers (`(BVCM-35132)`, `[Japan]`,
  `(Deluxe Edition)`, etc.) when comparing release titles, preferring the cleaner
  equivalent title in `choose_text` so EAC `.cue` rips no longer conflict with
  clean embedded `ALBUM` tags.
- Added `MELODEE_AUTO_INGEST_PURGE_EXTENSIONS` to immediately delete configured
  non-audio extensions (including dotfile markers such as `.blackbeard-album`)
  from inbound drops during scan, letting the bottom-up pruner remove empty
  parent/child directory trees, plus `PUT /api/v1/admin/configuration/purge-extensions`
  and `runtime_setting` (`0123_runtime_setting.sql`) for live updates without
  restart (`ADR-0016`).
- Improved ingest metadata fallback: `DirectoryNameParser` now parses leading
  `YYYY.MM.DD` / `YYYY-MM-DD` dates with em-dash/en-dash separators and climbs
  past numbered grouping folders (`01 — Albums`, `02 — Misc`); multi-artist
  directories without `ALBUMARTIST` infer `"Various Artists"`; and
  `enrich_source_from_musicbrainz_mirror` falls back to exact unambiguous
  `mb_live.artist` matches and syncs `source.year`.
- Added `ep`, `single`, and `remix` to `ReleaseClassification`
  (`0122_release_classification_ep_single_remix.sql`), OpenAPI `classification`
  enums, ingest type-hint mapping, artwork provider matching, and MusicBrainz
  mirror classification mapping (`ADR-0016`).
- Added nullable `outcome_detail` column (`0121_artwork_target_outcome_detail.sql`)
  and additive `outcomeDetail` field on `ArtworkSearchTarget` (`GET /api/v1/admin/artwork-searches/{id}`)
  along with structured `tracing::info!` rejection logs so operators see the
  exact reason an artwork candidate failed validation (`ADR-0016`).

### Changed

- Changed `MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS` to default to `0`
  (unlimited) for non-Brave artwork providers; setting a positive integer
  (`1`–`100000`) still enforces a per-provider daily cap, and
  `MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS=0` continues to disable paid Brave
  requests by default.
- Made `evidenceSummary` optional on `POST /api/v1/admin/artists/{artist_id}/relationships`
  (`CreateArtistRelationshipRequest`), omitting the child evidence row when left
  blank (`ADR-0016`).

## 1.18.0

### Added

- Added `GET /api/v1/admin/logs` (`admin_jobs` / `operations.read`) backed by a
  bounded in-memory tracing ring buffer (`MELODEE_LOG_BUFFER_CAPACITY`, default
  `10000`, max `100000`, sensitive field redaction, newest-first sequence cursor
  pagination and `q`/`level`/`target` filters; `ADR-0016`, `ADR-0073`).
- Added `MELODEE_DEFAULT_PAGE_SIZE` (default `25`) and `MELODEE_MAX_PAGE_SIZE`
  (default `100`, max `1000`) startup configuration, advertised via additive
  `defaultPageSize` and dynamic `maxPageSize` on `GET /api/v1/capabilities`,
  projected in `GET /api/v1/admin/configuration`, and enforced across all
  paginated API endpoints (`ADR-0016`, `ADR-0073`).
- Raised `GET /api/v1/admin/musicbrainz/artists/{artist_mbid}/releases` maximum
  `limit` from `200` to `2000` (default `500`) so prolific artists' older
  discographies are not truncated (`ADR-0104`, `ADR-0016`).
- Added `POST /api/v1/admin/releases/{release_id}/musicbrainz` and additive
  `mainArtistMusicbrainzId` on `ReleaseDetail` (`ADR-0104`, `ADR-0016`): links
  a selected MusicBrainz Release/Release Group from the local mirror, creates a
  `musicbrainz` Release alias when the MusicBrainz title differs from the Release
  title, fills missing release year/classification and placeholder track titles
  (respecting locks), and fetches the Cover Art Archive front cover via
  `fetch_for_provider` (supporting `*.archive.org` CDN redirects) when the
  Release has no active artwork.
- Native playlist list dynamic counts (`ADR-0105`, refining ADR-0038):
  `GET /api/v1/playlists` accepts `includeDynamicCounts=true` and returns
  optional `resultCount`/`hasMoreMatches` for policy-backed dynamic definitions.
  The bounded summary query now keeps the first `max_tracks` rows by ordinal,
  proves more matches with the extra row in the same parameterized UNION ALL
  query, and still allocates no evaluation session. Static and policy-less rows
  omit both fields; a summary timeout or actor failure also omits counts rather
  than making the playlist page unavailable. Capability `playlistListCounts`
  advertises the contract.
- Seeded random Track pagination (`ADR-0105`, refining ADR-0082):
  `GET /api/v1/tracks/random` accepts optional `seed` and `cursor`. Seeded mode
  orders the eligible set by `md5(seed || public_id), public_id`, returns an
  opaque `nextCursor` when more rows remain, and binds continuation to the
  account, seed and normalized filters. The no-seed mode remains the existing
  one-shot random selection; capability `seededRandomPaging` advertises the
  additive mode.
- Explicit native playback presence (`ADR-0105`, refining ADR-0071):
  - Migration `0120_playback_presence_occurrence.sql` adds optional
    `playback_id`/`played_ms` to `playback_presence` and a ten-minute
    `playback_presence_tombstone` table.
  - New `PUT /api/v1/playback/presence` (trackId, playbackId, positionMs,
    playedMs, state) and `DELETE /api/v1/playback/presence?trackId=...&playbackId=...`
    operations return `204` for applied and ignored stale operations. A new
    playbackId replaces the current occurrence; current progress keeps the
    greatest cumulative played time; stale occurrences are ignored via
    tombstones; completion/skip/stop clears and tombstones the occurrence.
  - Native streams accept `X-Melodee-Presence: explicit` to opt out of
    stream-derived presence. `GET /api/v1/admin/now-playing` optionally exposes
    `playedMs` and policy/duration-based `scrobbleThresholdReached`; capability
    `nativePlaybackPresence` advertises the feature. Presence never creates a
    `listening_event`; `POST /api/v1/plays` remains the terminal play fact.
  - The retention cleanup job prunes expired presence tombstones.
- Optional local MusicBrainz PostgreSQL mirror (`ADR-0104`, refining
  `ADR-0100`):
  - Migration `0119_musicbrainz_sync_job.sql` registering the
    `musicbrainz_sync` job kind, per-type control and schedule entry.
  - Streaming `tar` + `bzip2` → PostgreSQL `COPY` importer
    (`musicbrainz_mirror`) with SHA-256 verification, atomic `mb_staging` →
    `mb_live` schema swap, and automatic archive cleanup by default
    (`MELODEE_MUSICBRAINZ_KEEP_ARCHIVES=false`).
  - Four additive `/api/v1/admin/musicbrainz/*` endpoints (`status`, `sync`,
    `artists`, `artists/{artist_mbid}/releases`) with capability and automation
    scope classification.
  - Local-first Release/Release-Group/Wikidata resolution in
    `artwork_providers` and non-destructive ingestion metadata enrichment in
    `IngestHandler` when the catalog Artist already has an accepted
    `musicbrainz` identifier.
- Additive optional provider identifier fields on `/api/v1` Artist and Release
  detail and edit operations (`musicbrainzId` and `wikidataId` on
  `ArtistDetail` / `ArtistEditRequest`; `musicbrainzReleaseId` and
  `musicbrainzReleaseGroupId` on `ReleaseDetail` / `ReleaseEditRequest`),
  reading and updating accepted rows in `artist_external_identifier` and
  `release_external_identifier` inside the revision-checked edit transaction
  (ADR-0016, ADR-0100).

### Changed

- `PageTrack.nextCursor` is now documented as an opaque endpoint-specific string
  instead of a UUID. Seeded random continuations are account/seed/filter-bound
  composite tokens; existing page cursors remain accepted unchanged.
- `GET /api/v1/artists/{artist_id}` now orders `releases` by `original_year DESC,
  title_key ASC, id ASC` (most recent release first, oldest last) with matching
  keyset cursor pagination.
- `requires_recent_auth` now gates only account (`/api/v1/admin/accounts*`) and
  storage-administration (`/api/v1/admin/storage/*`) mutations (alongside
  existing handler-level checks on self-service security endpoints); catalog
  curation, merge, review, lock, alias and artwork mutations require an
  authenticated session with the governing capability without five-minute
  step-up (ADR-0102, amending ADR-0072, ADR-0074, ADR-0086 and ADR-0087).

### Fixed

- Fixed Cover Art Archive candidate parsing in `artwork_providers` (`ADR-0100`):
  accept numeric JSON `id` values alongside strings and upgrade
  `http://coverartarchive.org/` and `http://archive.org/` candidate URLs to
  HTTPS, plus log candidate download failures at `WARN` level.
- Hardened local MusicBrainz mirror artwork resolution and observability
  (ADR-0104): `match_dump_entry` now strips `cover_art_archive.` prefixes in
  CAA archives; `resolve_release_for_artist_mbid` falls back to title-only
  matching when all candidates share a single Release Group;
  `resolve_release_identities` bypasses stale non-local `ambiguous` cache rows
  when `mb_live` is ready; `MusicbrainzSyncHandler` clears stale `ambiguous`
  rows from `artwork_identity_resolution` after import; and `artwork_providers`
  / `ArtworkSearchHandler` log structured per-target resolution and outcome
  details.
- Hardened Now Playing presence inference across Native API, OpenSubsonic and
  Jellyfin stream paths (ADR-0071): `304 Not Modified` stream responses and
  OpenSubsonic `/rest/stream` / Jellyfin `/Audio/{item_id}/stream` now refresh
  `playback_presence`; tiny 1–2 byte `Content-Range` probes are ignored;
  mid-track range requests estimate `position_ms` from `start / total * duration_ms`
  and preserve `started_at` on active same-Track updates; native interactive
  sessions key by stable `family_id`; `POST /api/v1/plays` clears presence for
  the matching Track on `completed`/`skipped`/`interrupted`; and `now_playing::list`
  filters `state = 'playing'` in SQL before applying `LIMIT`.
- `musicbrainz_json` now uses a MusicBrainz-compliant `User-Agent` with project
  URL and retries short `503`/`429` rate-limit responses (`Retry-After` ≤ 5 s)
  up to 3 times inline; `fetch_json` no longer trips the host circuit breaker
  on `503` responses carrying an explicit `Retry-After` header (ADR-0100).
- `provider_artwork::fetch` now follows up to five HTTP redirects while
  revalidating scheme, credentials, optional host allowlist, public-IP DNS
  resolution and pinned sockets on every hop so redirecting public artwork URLs
  such as Cover Art Archive `/front` succeed safely (ADR-0103, amending
  ADR-0096).
- `resolve_release_identities` now corroborates a missing Artist MBID through
  `resolve_artist_identities` (still requiring 2+ distinct Releases) before
  resolving a Release on MusicBrainz, and `resolve_release_match` accepts
  multiple identical-tracklist pressings belonging to the same MusicBrainz
  Release Group and Artist MBID instead of marking them ambiguous (ADR-0100).

## 1.17.0 — Artwork manager, provider discovery and configurable artwork size (2026-12-22)

### Added

- `MELODEE_ARTWORK_MAX_BYTES` (1–536870912 bytes, default 52428800 = 50 MiB)
  configures the maximum source image size for catalog artwork uploads, account
  avatars, manual URL fetches and provider candidate downloads (ADR-0101,
  amending ADR-0049 and ADR-0096). Invalid values fail startup. The capabilities
  response exposes the effective value as the additive optional
  `maxArtworkBytes` field, and the route body limits use the configured value
  instead of fixed 10 MiB/2 MiB constants. Decoded dimension and pixel bounds
  are unchanged.
- Configurable preferred candidate dimensions and per-worker-process
  per-provider concurrency; CAA thumbnail metadata ranks candidates nearest the
  preferred size first.
- Migration 0118 adds `artwork_provider_attempt`; target processing records
  per-provider outcomes, failure codes and retry delays.
- Artwork discovery manager (ADR-0100, migration 0110): purpose-aware local
  classification, durable search batches and targets, conditional primary and
  additional publication, owner locks, reversible incorrect-image exclusions,
  visual fingerprints, provenance and release external identifiers. New
  administrative operations submit/preview/cancel/read artwork searches, inspect
  provider status, lock/unlock an owner purpose, restore a retained revision and
  list/revoke exclusions. The `artwork_search` job and schedule kind are
  registered with a bounded local-time nightly guard and one batch per local
  date.
- Migration 0111 adds proposed, expiring MusicBrainz/Wikidata identity evidence
  and the read-only `GET /api/v1/admin/artworks/{owner_kind}/{owner_id}/identity`
  operation. Missing Release/Artist identity can be resolved with independent
  corroboration and metadata fingerprints; proposed evidence never writes the
  accepted canonical identifier tables.
- Ordered artwork provider adapters for Cover Art Archive (Release and verified
  Release Group), fanart.tv, TheAudioDB and verified Wikidata/Wikimedia Commons.
  Provider adapters are worker-only, disabled by default, use verified typed
  identity, explicit redirect-host policy, bounded candidate downloads, decoded
  dimension/aspect floors, shared daily request counters, negative lookup cache
  and safe provenance. Brave Image Search is review-only, requires a provider key
  and request/spending allowance, and cannot be configured for automatic mode;
  explicit review candidates and preview bytes are held only in API process
  memory for 30 minutes, with no PostgreSQL or storage persistence, and selection
  revalidates owner, purpose, exclusions, current identity, expected revision,
  lock and review mode before conditional publication. Review search submission
  now queues an `artwork_search` review job and returns `202` with a request id;
  `GET /api/v1/admin/artwork-alternatives/{request_id}` polls the worker status
  and transient candidates, so provider calls occur only in the worker. Additional Artist gallery
  images have an independent multi-select replacement batch by image id and
  revision without retiring the Artist primary. Local and remote
  per-purpose/origin dimensions and aspect floors are configurable through
  `MELODEE_ARTWORK_LOCAL_*` and `MELODEE_ARTWORK_REMOTE_*` variables. Configuration is additive through
  `MELODEE_ARTWORK_PROVIDERS`, provider credentials, request/candidate/timeout
  and nightly settings documented for operators.

- Nightly preview includes per-owner-type backlog and eligibility breakdowns.
- Batch and detail responses include owner-type and provider outcome totals plus
  enumeration/lookups completion flags.
### Fixed

- Provider outcome totals use the latest durable provider attempt and count the
  actual unchanged outcome codes; batch execution uses a session advisory lock
  without holding a transaction across provider network work.
- Nightly-slot ticks coalesce with an existing active batch job; restore after
  derivative pruning is covered by the API upload/prune test.
- Artwork provider status includes supported purposes, required identifiers
  and per-purpose effective provider order.
- Owner artwork inventory accepts an optional primary/additional role filter;
  the Admin UI uses it for primary history and restore.
- Operator artwork locks take the publication owner lock; cancellation shares
  the batch row; nightly cursors preserve unadmitted owners and reset on
  exhaustion; exact additional bytes deduplicate across purposes.
- Release text resolution requires a verified/accepted Artist MBID instead of
  name or alias equality alone.
- Failed artwork targets receive bounded deterministic retry jitter; broadcast
  release groups are excluded from studio text resolution.
- `POST /api/v1/admin/artwork-searches` declares 202 in the OpenAPI artifact;
  the nightly runtime cap uses the live clock; explicit refresh preemption
  ignores manual fill batches; resolver candidates honor reject decisions and
  source release-group conflicts.
- MusicBrainz artist resolution vetoes a candidate differing from a
  source-proposed artist MBID and records the conflict.
- Source release-type hints map to the independent Release classification, and
  ART-09 text resolution filters on the source classification when known.
- Approved Release/Artist aliases participate in MusicBrainz text search and
  candidate corroboration, and are included in metadata fingerprints.
- A MusicBrainz release candidate differing from a source-proposed release or
  artist MBID becomes a recorded conflict instead of provider identity.
- Automatic fill targets yield to explicit refresh work both at claim and
  before publication; the refresh retains its expected revision and exclusions.
- Legacy gallery filename ownership uses bounded artist/front tokens rather
  than substring matching.
- Source accepted-id recovery honors rejected match decisions; automatic fill
  claims yield to pending manual/replacement work for the same owner/purpose.
- Artwork dimension validation uses post-orientation display dimensions from
  the decode pipeline instead of raw coded dimensions.
- Legacy post-commit cover scanning ignores unapproved nested directories such
  as another Release; nightly owner admission uses the combined limit with
  backfill; and evidence keys fingerprint provider policy configuration.
- Nightly windows reset when the local date changes; the configuration audit
  view includes provider spending, concurrency, nightly, coalescing and quality
  settings; API implementation status reflects ADR-0100.
- Artist coalescing configuration is applied; exclusion revocation clears the
  owner/purpose lookup cache; review searches honor credential blocks; the
  nightly runtime window uses persisted batch timing.
- Active gallery deduplication applies across purposes for replacement and no
  longer bypasses the digest check.
- Resolver Retry-After is propagated; the nightly due date wraps across local
  midnight; publication owner loss becomes a skip; target detail paging fetches
  the extra row at limit 200.
- Fallback sidecar evidence is read through bounded no-follow regular-file
  checks; group-based providers share one edition guard.
- Review searches share per-provider concurrency; preferred candidates rank by
  shortfall then overshoot; provider queueing passes track evidence; wikidata
  modes gate QID calls; group-based providers share the edition guard;
  rejected-source fallback reads trusted sidecar names.
- Local additional artwork is promoted before remote replacement providers;
  Release Group art is skipped for edition-distinguished Releases; text-only
  Release matches require ordered track sequences and tolerate a reissue year.
- Preview validates mixed scopes, implicit replacement, owner eligibility and
  Artist-discography membership; `wikidata` is a configurable provider id;
  review-mode candidates obey provider destinations; source-rejected recovery
  queues missing provider work.
- Fallback source resolution prefers readable tags; text-only Release matches
  require track-sequence corroboration when both sides have tracks.
- Automatic candidate downloads stay on provider destinations unless an
  allowlist is configured; explicit wikidata mode controls QID lookup; mixed
  primary/additional targets are rejected; source-rejected recovery retries
  transient local changes.
- Provider-attempt history is retained for 90 days by operational retention;
  attempt write failures are reported in logs.
- Cached proposed identity evidence is used without a live resolver; not-ready
  providers and all-rejected candidates record durable attempts, and
  all-rejected candidates write a conclusive negative cache.
- Poor-quality replacements require measured detail improvement; an enlarged
  low-detail copy becomes an `artwork.quality.review` outcome.
- Transient local artwork file changes audit and retry ingestion; accepted-ID
  providers run before a resolver-outage target is deferred.
- Transient MusicBrainz identity-resolver outcomes defer the target with a
  retry delay; conclusive no-match and permanent failures do not defer.
- Nightly preview counts now use the admission-equivalent evidence-key and
  provider-prefix cache filter; deferred owners remain eligible and are reported
  separately.
- Exhausted nightly passes persist null cursors for the next pass; terminal
  failed targets clear `next_attempt_at`; provider status reflects the shared
  daily request allowance and review-only readiness.
- Accepted-ID owner resolution withholds name fallback when the source id is
  accepted on a different Owner; post-commit extras exclude system Artists and
  thumbnails; nightly preview excludes conclusive cache from eligible and
  exposes cached; provider status follows configured order with review-ready
  labeling; interactive artwork jobs use priority 10.
- Enqueue failures leave an artwork batch pending; an idempotent replay now
  re-enqueues the missing worker job rather than returning a cancelled batch.
  Contract pins and consumer README/website references now distinguish the
  published v1.16.0 baseline from the unreleased artwork candidate.
- Local thumbnails are skipped as additional images when a real front exists;
  replacement checks the current primary's backing storage and reports
  `artwork.storage.current_unavailable`; cached Release Groups must reference
  the accepted Release id.
- A new artwork worker attempt recovers running targets immediately instead of
  waiting ten minutes, and local recovery records changed/vanished files as
  transient outcomes. Classifier marker matching is token-bounded with
  Release-title collision ambiguity. Contract metadata now cites ADR-0100 and
  the contract docs/evidence carry the current 267/328/159/444 surface and
  digest.
- Source-provided MusicBrainz ids are not returned from the identity cache
  until corroborated; accepted Release ids resolve a missing Release Group id
  for CAA group/fanart/TheAudioDB fallback; nightly cache filtering uses the
  provider prefix plus resolution age so conclusive misses are skipped with the
  resolver enabled. Added the Artist coalescing delay setting.
- MusicBrainz release resolution rejects candidates whose artist MBID conflicts
  with the local Artist's accepted MBID; the recovery scan budget is now
  name-aware so named Release fronts are classified as primaries before the
  budget is consumed.
- Added migration 0117's active-nightly unique index to serialize concurrent
  sweeps; MusicBrainz query terms are escaped rather than stripped; packaging
  classification precedes generic release-title fronts; and local recovery
  preserves release-root precedence, sniffs the actual JPEG/PNG/WebP type and
  rejects built-in placeholders, blank images and corrupt files.
- Bulk batch creation now retains stale expected revisions as skipped targets
  with `artwork.target.changed` instead of rejecting the entire batch; preview
  totals exclude them.
- Added a configurable daily per-provider spend cap enforced with the request
  budget; exceeding requests defer.
- Legacy system/Various Artists no longer receive local artist.jpg/band.jpg
  artwork. Per-target attempts use their own clock for retry timestamps, manual
  Run-now uses the nightly trigger/overlap/cache rules, and `prepare` rejects
  bytes whose actual image format disagrees with the declared media type.
- Legacy artwork rows with a null visual fingerprint are lazily backfilled from
  the stored original on the artwork's volume before exclusion/quality checks.
- Provider identity now filters proposed and accepted MusicBrainz/Wikidata ids
  through scoped `match_decision` rejections before any provider lookup; rejected
  identifiers no longer reach CAA, fanart.tv, TheAudioDB or Wikimedia.
- Poor-quality replacement acceptance now requires a same-composition candidate
  with at least a fourfold pixel improvement; weaker improvements become
  `artwork.quality.review`. The nightly scheduler resumes an active nightly
  batch rather than overlapping it with a new sweep.
- Provider retry delays are now converted to absolute retry timestamps before
  target persistence; manual and selected batches reschedule pending work after
  graceful worker cancellation instead of stalling. Wikimedia Commons candidates
  require a recognized free license and persist the license in attribution and
  evidence.
- Accepted MusicBrainz ids now take precedence over cached proposed identity
  evidence. ART-09 rejects a name/alias match whose accepted id conflicts with
  the source id, and primary image candidates receive their own bounded scan
  budget so technical files cannot crowd them out.
- Nightly admission now excludes conclusive no-match cache rows whose stored
  evidence key matches the current provider configuration when the MusicBrainz
  resolver is disabled; a changed key remains eligible.
- Migration 0115 adds shared provider credential-failure state. Provider JSON
  and candidate fetches honor the existing host circuit; credential rejection
  blocks the provider across owners for one hour and is reflected in the
  provider-status response.
- Migration 0114 adds the shared provider throttle table. MusicBrainz requests
  reserve one-second slots across workers instead of using a process-local
  mutex. Release-group fallback is skipped when an accepted Release edition id
  is known.
- ART-09 recovery and source search queueing resolve existing owners through
  accepted MusicBrainz ids and Artist/Release aliases as well as names.
- Artwork exclusion read/write failures now fail the target with a retryable
  code instead of silently losing an incorrect-image decision or bypassing
  existing exclusions.
- Worker timeout/shutdown now leaves a durable batch resumable; only an
  operator cancellation marks it cancelled. The nightly runtime cap range is
  limited to the two-hour job timeout (1–120 minutes).
- Migrations 0113/0116 remove the cross-batch target-suppression index and
  enforce one running target per owner/purpose. Pending targets remain visible;
  a short claim-time advisory lock avoids races, and provider work no longer
  holds a database transaction open across network calls. Cached proposed
  identity is loaded for Artists and review searches only when no accepted id
  exists.
- ART-09: the real ingest handler recovers valid local Artist and Release
  artwork for existing owners before the audio pipeline can early-return or
  roll back an audio effect. The pass is read-only for owner resolution,
  independent per owner, bounded, no-follow, decode- and dimension-validated,
  conditional under the owner lock, and never creates catalog entities,
  clears audio reviews, writes an audio receipt or grants cleanup. Technical
  analysis and provenance images are excluded; logos, booklets and other
  purpose-classified additional imagery are retained for new owners as well. The
  scan stays inside the discovered Release root and conventional artwork
  subdirectories, ignores unrelated nested Release directories, and includes
  direct children of approved cover roots.
- Local classification is conservative for ambiguous names: release titles such
  as `Spectrum`, `Frequency` and `Tracks` are not globally technical, Artist
  ownership is not guessed from arbitrary substrings or bare numbered files, and
  explicit analysis directories remain excluded. Automatic cover ingestion uses
  conditional publication so a manual upload wins during a race. Provider
  downloads require JPEG/PNG content types. Failed targets requeue up to three
  attempts before terminal failure, only conclusive no-match providers populate
  the negative cache, and explicit manual search bypasses that cache. Confirmed
  system-Artist compilations recover Release covers without guessed Artist
  imagery. The owner artwork list accepts `current=primary` for an authoritative
  current-primary read.
- Local recovery now avoids storing losing Release fronts as additional art,
  while losing Artist portrait candidates remain gallery additional images;
  front thumbnails retain front purpose. The supplied directory-scenario dataset
  is now executable for S01-S12 and S14-S15 (14 of 15; the changing-file case
  remains pending).
- Review-alternative submission, worker search and selection now accept
  providers configured in automatic mode as well as review-required mode,
  within the shared budget; selection still requires an explicit operator
  request.
- Local artwork recovery now records the discovered device/inode identity for
  each Release-root and cover-root image and revalidates it when opening the
  candidate. A concurrently replaced file is rejected; other valid images still
  recover, and the affected owner can be retried.
- Ingest now preserves source-provided MusicBrainz Release/Artist/Release Group
  ids from `melodee-metadata.json` and embedded tag fields as proposed, expiring
  identity evidence. The evidence can satisfy provider identity without the
  MusicBrainz resolver and is never written as an accepted canonical id;
  malformed or unsupported values are ignored safely.
- ART-09 fallback recovery now runs before reporting a recoverable source
  description rejection (malformed/oversized sidecar, entry bound or incomplete
  metadata), using directory-name/audio-tag metadata and a bounded audio scan.
  It still only attaches to existing owners and never alters the audio outcome.
- Artwork provider configuration adds `MELODEE_ARTWORK_NIGHTLY_MAX_MINUTES`
  (default 120, range 1–120); the provider-status and nightly-preview responses
  expose the effective cap. Nightly worker runs stop admitting work at the cap
  and defer remaining pending targets to the next available run.
- Migrations 0112/0113 replace a cross-batch target-suppression index with
  preserved pending targets. Migration 0116 adds a running-target uniqueness
  rule; claims take a short advisory lock per owner/purpose so only one target
  runs at a time, without holding a transaction across provider calls. Explicit
  replacement targets are claimed first.
- Nightly target selection now excludes only locked and already-pending owners
  and lets the manager perform evidence-key-aware lookup-cache rechecks, so
  cached misses can be reconsidered after configuration or evidence changes.
- Identity-evidence publication checks now match cached proposed evidence without
  a cache suffix and skip the proposed-row check for accepted canonical
  identities. Artist logo fills are not blocked by a portrait primary, purpose
  locks cover automatic additional artwork, and classifier directory ownership
  uses whole-word markers.
- Review-alternative selection now passes the search's identity evidence into the
  publication recheck and records a reversible `incorrect` exclusion for the
  replaced image when the operator supplied that reason.
- Provider search now distinguishes incomplete searches from complete no-match:
  failed/not-ready providers set a deferred or needs-review outcome, candidate
  transport failures defer, and deferred/needs-review decisions are cached with
  a bounded transient window for nightly preview reporting.
- Repeated conclusive provider no-match cache entries now escalate from seven to
  thirty days; a changed evidence key remains a fresh seven-day miss.
- Newly committed Release ingest now runs classifier-backed local recovery after
  the audio effect, allowing named-title fronts and thumbnail fallbacks to fill
  a missing primary; the existing additional pass remains as a bounded duplicate
  guard.
- Manual replacement triggers now bypass the negative provider cache, Artist
  logo targets always publish as additional artwork, and the owner-artwork
  panel no longer falls back to an additional row when the authoritative
  primary read is empty. Local recovery directory approval now requires
  whole-word matching for `art`, `band` and `cd` markers.
- ART-09 recovery now prefers a readable embedded front over a local thumbnail
  fallback, preserving the dataset's stated precedence.
- Local artwork classification now normalizes typographic apostrophes/quotes,
  recognizes `mini-` thumbnails, keeps thumbnail fallback eligibility for
  unknown names, and avoids promoting front names in Artist-scoped directories.
  An acceptance harness now executes all 140 supplied inbound cases.
- Candidate image download errors now carry an optional provider retry delay;
  automatic artwork targets persist that delay as their next-attempt time.
- Nightly artwork target selection now excludes locked owners, owners with
  active pending/running fill targets, and owners with unexpired deferred,
  needs-review or no-match cache evidence. The nightly preview exposes the
  no-match cached count.
- Migration 0110's legacy purpose backfill now applies only to primary rows;
  additional gallery rows remain `unknown`. The `artwork_search` job kind allows
  two concurrent workers, reserving a worker for interactive searches while a
  nightly batch runs.
- Review-only alternatives now apply the durable owner/purpose pairing check at
  submit and selection, rejecting pairs such as Release `artist_logo`.
- ART-09 recovery's primary check is purpose-specific, embedded fronts honor
  configured local minimum dimensions, and retained WebP originals can be
  restored through the catalog-upload preparation path.
- Artwork publication now verifies the current worker attempt lease and current
  unexpired identity evidence inside the owner-lock transaction. A lost attempt
  or changed evidence returns a stale publication reason and reclaims staged
  files.
- Provider fetch errors now preserve a numeric `Retry-After` delay for 429 and
  5xx responses (bounded to 24 hours), and the deferred target records that delay.
- ART-09 recovery now includes a bounded embedded-picture extraction lane for
  Release fronts, so corrupt or early-rejected audio can still contribute a
  verified embedded cover before the pipeline exits. The extraction honors the
  same decode/size checks and a conditional missing-primary publication.
- Automatic provider searches now charge each candidate image download to the
  shared provider budget, not only the initial search request.
- `POST /api/v1/admin/artwork-searches` accepts an optional `Idempotency-Key`
  header and deterministically reuses the existing batch on identical replay;
  no additional job is enqueued. The optional header is documented in OpenAPI;
  the Admin UI reuses it for retry and the CLI accepts `--idempotency-key`.
- The nightly artwork preview now reports eligible, locked, already-pending and
  deferred owner totals alongside the raw Artist/Release backlog.
- Local artwork recovery now sorts primary candidates by established front-name
  order and natural numeric order instead of lexicographic scan order.
- The authoritative owner artwork listing/detail now includes optional
  provenance (provider, attribution, decision evidence, external/provider image
  ids, match confidence) for current and retired revisions, not only the
  stored source kind and dimensions. The authoritative artwork owner listing
  exposes purpose, current primary
  checks consistently filter the primary role, and missing-artwork reports now
  require a purpose-appropriate primary. Failed search targets waiting for a
  retry now schedule a durable follow-up `artwork_search` job. Unknown vendor
  names such as `Card 01.jpg` remain unresolved instead of becoming booklet art.

- The shared NFO parser now strips trailing track durations in bracketed,
  parenthesized, `hh:mm:ss` and dash-separated forms, recognizes bracketed track
  positions and `|` separators, and reads nested XML `<track>` elements and XML headers followed by plain
  tracklists instead of dropping their tracks. Inbound discovery also strips a per-track `Artist - Title`
  NFO prefix when it matches known track performers, preventing false
  `source.incomplete` `track_title` conflicts with embedded tags (ADR-0090,
  ADR-0094, ADR-0097). No API contract or schema change.
- `POST /api/v1/admin/ingest/sidecar-inspector/parse` now populates the optional
  source `line` on `encoding.ambiguous` diagnostics and reports the competing
  CP1251 and CP1252 code pages with the byte offset of the first differing byte
  instead of a generic message. Sidecars whose bytes decode identically under
  CP1251 and CP1252 are decoded and labelled `CP1251/CP1252 shared` by the
  shared decoder used for ingestion and inspection (ADR-0094, ADR-0097). No
  contract schema changed.

### Changed

- `GET /api/v1/artists/{artist_id}` accepts an additive `artwork=all|missing`
  filter applied before Release pagination, and the Admin UI uses a server-side
  discography total for all-missing cover work (ADR-0100). No published
  operation or response field was removed.
- `GET /api/v1/artworks/{owner_kind}/{owner_id}` now answers
  `Cache-Control: no-cache` (revalidation against the strong SHA-256 ETag)
  instead of `public, max-age=300`. A replaced or newly attached cover is
  observable on the very next request instead of up to five minutes later;
  unchanged artwork still answers conditional requests with `304` without
  transferring bytes. The revisioned derivative route keeps its immutable
  one-year policy and private playlist artwork keeps `private, no-store`. This
  is a backward-compatible correction under
  [ADR-0016](../design/ADR/0016-ecosystem-versioning.md); no operation, schema
  or authorization semantics changed, so the contract artifact is unchanged.

## 1.16.0 — Sidecar discovery, Release aliases and File Inspector (2026-12-19)

### Added

- Added shared sidecar parsers (`whipper.log`, `dbpoweramp.log`,
  `cuetools.log`, `playlist.pls`, `playlist.xspf`, `checksum`, `ffp`,
  `lyrics.lrc`, `ffmetadata`, `toc`) and expanded `accuraterip` (CTDB), `nfo`
  (scene headers, bare tracklists, XML track `<file>`), `quality.text`
  (ReplayGain), and `cue` (`REM DISCNUMBER`) in `melodee-metadata` (ADR-0097).

### Fixed

- Fixed shared sidecar decoder/detector bugs: CP1252/ISO-8859-1 plausibility
  disambiguation, bracketed INI/CTDB headers no longer claimed as JSON, SFV
  vs. whipper YAML collision, M3U vs. checksum collision, dropped rip-log
  `TrackFile` claims, CUE `INDEX 01` monotonicity check across tracks, and
  incomplete XML NFO `PARTIAL` diagnostic reporting (ADR-0097).

### Added

- Read-only sidecar inspection operations are available to administrators with
  `admin_storage` and interactive sessions: `GET /api/v1/admin/ingest/sidecar-inspector` describes the
  supported formats and bounds, and `POST
  /api/v1/admin/ingest/sidecar-inspector/parse` accepts one multipart file and
  returns a bounded report of file statistics, fields or tables and parser
  diagnostics. CUE, NFO, M3U/M3U8, SFV, LOG, TXT and JSON use the same bounded
  parsers as inbound discovery; the reserved `melodee-metadata.json` name is
  identified separately. The file is held in request memory only and is not
  stored, enqueued, logged as content or applied to a Release. Supported content
  with parse failures returns a report rather than an HTTP error. Additive
  administrative operations under ADR-0016 (ADR-0099).
- Native search responses now include a required `counts` object with complete
  `artists`, `releases` and `tracks` match totals. Counts ignore page size and
  cursors, are populated for every type regardless of the `type` filter, and use
  the same eligibility, deduplication and bounded Artist relationship discovery as
  the result pages. This is an additive response field (ADR-0016).
- Release aliases (ADR-0098, migration 0109) are scoped alternate names stored in
  `release_alias`. Administrative operations list, create, update and delete them
  at `/api/v1/admin/releases/{release_id}/aliases`; Release detail exposes a bounded
  alias collection. Native search matches aliases only in explicitly allowlisted
  scopes and counts each Release once. Aliases are discovery metadata and never
  resolve, merge, rename or feed ingestion identity. Release merge transfers
  unique scoped aliases and deletion removes owned aliases.
- Sidecar parsing and per-source field resolution now use the shared
  `melodee-metadata` crate (ADR-0097). The API retains technical source identity
  and CUE split authority. EAC application/version recognition is separated from
  EZ-CD, XLD and the generic log fallback; extraction dates are not release years.
- Versioned v2 metadata validation and scoped operator targets are supported by
  the shared model. Ordinary or generated v2 documents are not evidence and are
  never recursively ingested. Legacy operator sidecars and retry/review behavior
  remain in place.
- Automatic ingestion now stages the resolved v2 document in a private run-owned
  file outside watched inputs, validates and reads it back, and constructs
  Release/Track input from that representation. Staging is removed on success,
  error and cancellation; a staging failure is diagnostic and does not block
  otherwise valid audio. Technical CUE boundaries, source identity, cover work
  and publication remain outside the document's authority.

### Changed

- Legacy user-state Track resolution now accepts a native media duration equal
  to or longer than the legacy duration, including remasters and re-releases with
  no upper bound, while a shorter native duration remains eligible only within
  2 s. Title, primary-Artist fallback, retired-Track exclusion and
  unique-candidate rules are unchanged. `POST /api/v1/admin/legacy/reconcile`
  candidate hints use the same duration comparator and remain review-only. No
  contract change (ADR-0011, ADR-0041; owner instruction, 2026-12-19).

### Fixed

- `POST /api/v1/admin/artists/{artist_id}/aliases` now reports a duplicate scoped
  alias as HTTP 409 with `alias_already_exists` instead of an internal error.
  Release alias mutations use the same conflict response.

## 1.15.0 — Public listener profiles, artwork and catalog sorting (2026-12-18)

### Added

- `GET/PATCH /api/v1/profile/settings` (ADR-0095) for owner-controlled public
  visibility, display name, tagline, selected verified email display, website
  URL display, stable public profile key and paths. Both operations are
  interactive-only; the mutation requires recent authentication, enforces the
  active-account display-name duplicate rule, validates a verified active contact
  for the selected email, rejects non-HTTP(S) or credentialed website URLs, and
  audits changes.
- `POST/DELETE /api/v1/profile/avatar` for self-service avatar upload/removal via
  the existing artwork/Storage Volume pipeline; both require recent
  authentication.
- `GET /api/v1/public/profiles/{identifier}` and
  `GET /api/v1/public/profiles/{identifier}/avatar` (ADR-0095). The identifier is
  the stable profile key, the account public id or an active verified email
  contact; unknown, private and disabled accounts are indistinguishable (`404`).
  The response is an explicit allowlist: display name, tagline, creation time,
  optional displayed email/website, avatar URL, all-time qualified listening
  totals, a bounded 30-day report with top Tracks/Artists/Releases, recent
  qualified plays and active public playlists. Devices, sessions, compatibility
  credentials, now-playing, favorites, ratings, dislikes, pins, capabilities,
  account settings and non-displayed contacts are never included.
- Migration `0108_account_public_profile.sql` creates one settings row per
  account with a random 128-bit profile key, a trigger for later accounts and a
  backfill for existing accounts.
- Public profile identifiers are redacted from API access logs; the edge routes
  `/user/` to the Auth UI and `/api/v1/public/profiles/` to the API with a
  per-source rate limit and route-class logging.
- Catalog artwork upload (`POST /api/v1/admin/artworks/{owner_kind}/{owner_id}`)
  now accepts `image/webp` for Artist, Release, Track and Playlist owners in
  addition to `image/jpeg` and `image/png`. The stored original keeps
  `media_type = image/webp` and a `.webp` extension; 100/250/500 px delivery
  derivatives remain JPEG. Account avatar uploads and provider artwork fetches
  remain JPEG/PNG only (ADR-0049-C04). The change is additive under `/api/v1`
  (ADR-0016) and does not change the contract's operation/schema counts.
- `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` now accepts any
  public HTTPS image URL by default instead of returning `503` when
  `MELODEE_ARTWORK_PROVIDER_HOSTS` is unset; a non-empty allowlist still restricts
  hosts. The operation keeps its capability gate, circuit, redirect/credential/
  private-address controls, 10 MiB JPEG/PNG response validation and artwork
  derivative pipeline (ADR-0096); client-policy rejections no longer open the
  host circuit. Published operation/schema descriptions were updated without
  changing response shapes.

- Release summaries returned by catalog browse, search, favorites and Artist
  detail now include the additive `hasPrimaryArtwork` boolean. It is true only
  when a non-retired `primary` artwork row exists for the Release; additional
  gallery imagery does not satisfy it (ADR-0054, ADR-0016). The field is optional
  in the schema, with no operation or schema count change.
- `GET /api/v1/artists` and `GET /api/v1/releases` accept optional `sort` and
  `direction` parameters and return optional `createdAtMillis` and
  `updatedAtMillis` fields on the Artist and Release list responses. Artists sort
  by `artist` or `created`; Releases sort by `mainArtist`, `release`,
  `originalYear`, `created` or `updated`. Sorting returns an opaque continuation
  cursor that must be used with the same sort and direction; omitting `sort`
  preserves the historical insertion order and public-id cursor, while a legacy
  public-id cursor is upgraded under the requested sort. Both operations keep
  their existing path, method and response schema; the additions are optional
  fields and parameters under ADR-0016, with unchanged operation/schema counts.

### Changed

- The `1.15.0` contract has 246 paths / 303 operations / 134
  administrative operations / 395 schemas. The change is additive under
  `/api/v1`; no published operation or field is removed or redefined. The Admin
  UI receives the regenerated contract artifacts but no profile-editing form.

## 1.14.0 — Robust inbound processing and operator actions (2026-12-18)

### Added

- `POST /api/v1/admin/storage/inbound/actions` (ADR-0094), requiring both
  `admin_storage` and `admin_catalog`, supports inbound-relative `retry`,
  `ignore`, `unignore` and `metadata` actions; `retry` enqueues ordinary ingest
  and refreshes watcher scan state, `ignore` marks the path skipped without
  deleting media, and `metadata` writes the bounded `melodee-metadata.json`
  override sidecar before retrying. All actions are audited and validate the
  inbound boundary.
- Inbound diagnostics now expose source policy revision, ignored actor/reason
  and stable-handled flag in `ingestState`, plus `stableHandledSkipped`,
  `ignoredSkipped`, `ignoredRootFiles`, `residueDirs` and `excludedSkipped` in
  `latestScan`; `auto_ingest_album_state` stores the source policy revision and
  operator ignore fields (migration `0107_inbound_robustness.sql`).

### Changed

- Watcher state is refreshed after any successful ingest (including ADR-0089
  reconciliation and manual retries), so complete sources leave the drop; stale
  revision state is re-armed and retry/ignore can bypass stable-handled skips.
  Review resolution/rejection re-arms the source and open review cases are
  deduplicated by source path/subject/reason (ADR-0094).
- Source metadata parsing is decomposed into focused directory, filename,
  equivalence, sidecar-decoding and CUE components called by the source manager,
  adding `Artist (YYYY) Title` directory shapes, `CDn_m`/`D-nn`/`PartNN` filename
  parsing, CP1251 legacy text decoding, resilient CUE metadata lines,
  `Last, First` artist equivalence, release-type title marker normalization and
  operator metadata overrides. Inbound scanning/consumption/state/classification
  is decomposed similarly under `ingest::inbound` with audiobook/spoken-word,
  ignored-root-file and residue reporting.

## 1.13.0 — Inbound review and ingest diagnostics (2026-12-16)

### Added

- `GET /api/v1/admin/storage/inbound/reviews` (ADR-0093), a read-only
  path-scoped diagnostics operation requiring both `admin_storage` and
  `admin_catalog`. It accepts optional `path`, `limit` (1..=200 immediate
  entries) and `reviewLimit` (1..=200 review items) and returns total/direct open
  review counts, reason counts with missing-field sets, per-entry summaries, a
  bounded review list, exact-path watcher/ingest state from
  `auto_ingest_album_state` and the latest watcher scan job/audit summary.
- Recorded review source paths are normalized against the selected volume inbound
  root, with component-boundary matching; query paths reject absolute/traversal
  input, absolute container paths are never returned, and unresolvable review
  paths are ignored.

### Changed

- Native API contract advances additively from `1.12.0` to `1.13.0`: one new
  administrative operation and six new schemas, with no removed or redefined
  operation/field. API product version, Admin UI (`2026.12.7`) and CLI
  (`2026.12.7`) pins advance; Auth UI stays `2026.12.1` with the new contract
  vendored. No migration is required.
- Release metadata generation now records that functional contract deltas are
  defined by the checked-in contract comparison rather than claiming no
  functional change occurred on additive releases.

### Fixed

- Auto-ingest scans now ignore loose audio files directly in the drop root and
  always descend into child release directories instead of treating the whole
  drop as a single failed release candidate. The scan audit includes
  `rootAudioFilesIgnored` (ADR-0004, ADR-0055).
- Review reconciliation records missing/unresolvable source paths on the
  exponential backoff state and skips sources with a queued or running ingest
  job (ADR-0089-C06), preventing unresolved historical paths from starving the
  200-candidate batch and blocking current open reviews from re-evaluation.

## 1.12.0 — Automatic CUE/metadata ingestion and review reconciliation (2026-12-16)

### Added

- Ingestion-owned native Rust single-file CUE + lossless image splitting (ADR-0090). One CUE
  with several tracks sharing one lossless `FILE` now produces one Track per
  segment cut at `INDEX 01`, normalized to the stored MP3 320 kbps / 48 kHz
  profile with per-track tags and segment-qualified exact-byte reuse. Missing
  release/track metadata is completed from CUE, JSON sidecars, all M3U/M3U8
  playlists (`#EXTINF`, `#EXTALB`/`#ALBUM`, `#PLAYLIST`, `#EXTART`/`#ARTIST`,
  `#EXTDATE`/`#DATE`, `#EXTYEAR`/`#YEAR`), EAC/XLD/EZ logs (UTF-8/UTF-16),
  plain-text NFO and DR/quality tracklists, embedded tags (release-date aliases
  and `;` multi-artist candidates), filename patterns (`01 - Title`,
  `02. Title`, `Artist - Album - 01 Title`, `076 .Artist. Title`, known-Artist
  affix stripping) and structured directory/ancestor names (`{YYYY}`,
  `(YYYY, Label)`, dotted/leading years, `Artist - YYYY - Album`, CD/disc
  folders, reversed nested Title/Artist folders, VA/QOBUZ.VA markers).
  Typographic punctuation differences are normalized for conflict comparison;
  SFV/ACCURIP remain non-inventing evidence. The operator splitter is no longer
  required and ADR-0088 is superseded.
- Automatic-ingest scans remove truly empty directories under the watched drop
  bottom-up, bounded and fail-closed, and report `emptyDirsRemoved` in the
  `ingest.auto.scan` audit row (ADR-0091).
- Review reconciliation (ADR-0089). A bounded internal `review_reconcile` job
  re-enqueues ingestion for sources that still carry an open review, gated by
  content-signature change detection and exponential backoff, so a stale case,
  an extractor improvement or an operator media edit heals on a later cycle
  instead of waiting for a release. Migration `0106` adds the
  `review_reconciliation_state` table and registers the internal job kind; the
  schedule is seeded once per installation. The job only re-enqueues ingest jobs
  inside the reserved inbound tree — it never ingests, moves or deletes media
  itself.
- Close-on-success primitive (ADR-0089). A successful ingest now closes every
  open review case for the ingested source, recorded as `rejected` with an
  explanatory note and retained as history (`resolved` stays reserved for an
  operator decision). Cases are keyed on the source path, so a review opened by
  an older operation is closed by a newer successful ingest of the same source.

## 1.11.1 — Ingest review-queue corrections and release-metadata tooling (2026-12-14)

### Added

- `cargo-fuzz` targets for every untrusted-input parser that needs no database,
  filesystem or network: CUE, NFO, M3U and SFV sidecars, file-name guesses, MQL
  queries and keyset cursors, genre tags, featured-artist extraction and search
  keys, dynamic-playlist import documents (ADR-0023) and legacy listener-state
  exports. `api/fuzz/` is a dev-only Cargo workspace so the API lockfile and
  dependency policy never resolve `libfuzzer-sys`. Run with `make fuzz`
  (`FUZZ_TARGET`, `FUZZ_SECONDS`); the `fuzz` CI job runs every target from its
  seeds on each push and pull request.
- Gate check `release-metadata`: `scripts/openapi-baseline-test.py` runs the
  release metadata tool against a disposable copy of the real artifact.

### Changed

- `scripts/openapi-baseline.py` requires `--release-kind baseline|increment`.
  `increment` records a MINOR or PATCH release over the previous published
  contract (ADR-0016), requires `--adr ADR-NNNN` for the governing record, and
  refuses a MAJOR (new URL major required), a non-increasing version, an unknown
  ADR, and a previous-contract status that calls a published contract
  unpublished. `PROVENANCE.json` moves to schema `/3` with `releaseKind`,
  `increment` and a `previousArtifact` object. No functional contract surface
  changes. The published 1.10.0 and 1.11.0 provenance notes remain as released.

### Fixed

- The release metadata wording defect described above: previous releases were
  stamped as the "first official … release baseline" over a "never published"
  previous contract (see `docs/api-versioning.md`).
- `to_release_input` reports the whitelisted `audio` field when a source yields
  no audio at all, instead of the `track` pseudo-field that migration 0007's
  review-field CHECK constraint rejects; the `source.incomplete` review case is
  now recorded instead of failing silently and stranding the directory. The
  ingest handler logs `create_operation`, `record_review` and audit failures on
  this path instead of swallowing them (ADR-0083 review-queue design, S1-04).
- The stale-review reaper resolves inbound-relative `ingestion_review.source_path`
  values against every active volume's inbound root (`resolve_inbound_root`)
  before judging a source missing; a review closes only when every resolution
  returns `NotFound` (ADR-0083-C02/C05). Absolute (track-level) paths are
  stat-ed verbatim as before, and an unresolvable volume mount fails closed.
- `stable_handled_skip_map` skips only directories whose seen signature still
  equals the accepted signature of the terminal failed/cancelled job, so a
  directory that changed afterwards stays emittable and the ADR-0051
  quiescence gate can re-enqueue it once stable; previously one defer made the
  directory unskippable-forever in practice (skipped before re-enqueue).

## 1.11.0 — Release merge, featured-artist repair and storage detail (2026-12-14)

### Added

- `POST /api/v1/admin/releases/{release_id}/merge/preview` and
  `/merge` provide a standalone Release merge (ADR-0086). The preview is
  read-only. Confirmation keeps the target metadata and main Artist, preserves
  Track artist credits, reuses quality-aware Track consolidation, refuses
  unresolved references, and requires recent authentication. The preview returns
  a fingerprint of both Releases and their memberships; Confirm must return it,
  and a changed preview is rejected with no writes. Each merge saves a report
  containing the source identity, Track membership snapshot, actor, optional
  reason and counts. `GET /api/v1/admin/release-merges` and its `{merge_id}`
  detail expose the history.
- `GET /api/v1/admin/storage/volumes/{volume_id}` returns every published
  volume field plus bounded location, byte and state counts for that volume.
- `POST /api/v1/admin/releases/{release_id}/feature-repair` repairs explicit
  trailing featured-artist clauses for Tracks on one Release (ADR-0087), skipping
  active locks, ambiguous artists and concurrent edits.
- Release detail now reports `trackCount`, `runtimeMs` and
  `runtimeKnownTrackCount` for card rendering. Runtime is the sum of known
  preferred Track durations; missing durations are reported by their coverage.
- Release edits accept an optional `kind` (`real` or `virtual`). Artist merge
  accepts an omitted reason, which is recorded as a generated audit reason.

### Changed

- Read-only Artist and Release merge previews no longer require recent
  authentication. The actual merges, feature repair and other administrative
  writes still require it.
- Featured-artist title parsing now runs before canonical Track matching and
  creates `featured_artist` credits without duplicating an existing artist/role.

- ADR-0084 excluded content disposition is an installation option: by default a
  spoken-word source stays in the drop (`ingest.spoken_word_skipped`); with
  `MELODEE_SPOKEN_WORD_DELETE=true` it is removed (`ingest.excluded_source_removed`)
  so the directory can drain. Known downloader residue dotfiles (`.DS_Store`, `.resume`,
  `.partial`, `.crdownload`, `.parts`, `.aria2`, `.stfolder`, `*.provenance.json`)
  no longer fail the janitor's hidden-content check; every other hidden entry still
  fails closed. A video-only directory is never touched.
- ADR-0085 robust release-year discovery: the directory-year fallback accepts
  `(YYYY)`, trailing brackets/parentheses, `-YYYY`, `_YYYY`, an all-digit name and a
  plausible trailing year, and falls back to up to two ancestor directories (never
  the inbound/drop names). Decorated dates, five-digit ids and title numbers such as
  `2049` are not evidence. CUE/NFO/tag evidence still takes precedence and the
  fallback never creates a conflict.

## 1.10.0 — Additive client context, mix filters and self-service avatar (2026-12-14)

A MINOR additive contract over the published 1.9.0 baseline. No operation is
removed or redefined; the URL major remains `/api/v1`. No migration is needed.

### Added

- Track display context: `Track`, `RecentTrack` and `PlaylistEntry` now carry the
  nullable fields `artistId`, `artistName`, `releaseId`, `releaseTitle` and
  `releaseYear`. A single bounded query per page fills the fields for
  `GET /api/v1/tracks`, `/tracks/random`, `/search` tracks, `/favorites`, dynamic
  playlist evaluation (`evaluated.items`), MQL execution, recently played Tracks
  and playlist entries. The representative Release is the first non-addition
  membership (an addition is the fallback); the representative performing Artist
  is the `primary_artist` credit by position.
- `GET /api/v1/tracks/random` accepts `favoriteOnly`, `minRating`,
  `ratingSource` (`mine` or `community`), `minCommunityRatingCount`,
  `excludeDislikedReleases` and `excludeDislikedArtists`. `minRating` is
  inclusive; a Track is excluded when any containing Release or any credited
  Artist is disliked. Community ratings aggregate only active accounts that
  opted in through `account_playlist_rating_sharing`; identities and individual
  values are never returned, and the minimum contributing count is enforced.
- `GET /api/v1/favorites/releases` returns the authenticated account's favorite
  Release page, ordered by the existing `release_favorite` storage order.
- `GET /api/v1/profile/avatar` serves the authenticated account's custom avatar
  bytes (or `404`) through the existing `OwnerKind::Account` artwork storage. It
  is available to interactive sessions and device credentials with
  `listener.read`, sets `Cache-Control: private, max-age=60` and a strong `ETag`,
  and honors `If-None-Match`. `Principal` adds nullable `avatarRevision`.
- `PortableTrackRef` in `/api/v1/user-state/export` adds nullable `releaseId`,
  `releaseYear` and `artistId` for the favorites, ratings and dislikes sections.
- `GET /api/v1/artworks/track/{id}` serves the representative containing Release
  cover when a Track has no own artwork, falling back to the existing placeholder
  only when no containing Release has artwork. Placeholder/variant headers and
  bytes behavior are unchanged.
- `GET /api/v1/capabilities` adds the feature flags `trackContext`,
  `mixFilters`, `communityRatings`, `favoritesReleases` and `accountAvatar`.
  `serverVersion` remains the API package version.

### Changed

- The OpenAPI contract is bumped additively from `1.8.0` to `1.9.0`; the
  machine-readable comparison is
  [`openapi-diff-1.8.0-to-1.9.0.json`](design/evidence/implementation/openapi-diff-1.8.0-to-1.9.0.json)
  (2 added operations, 6 changed schemas; 0 removed operations).

## 1.9.0 — source formats, catalog hygiene and the drop janitor (2026-12-13)

### Changed

- ADR-0083 stale-review reaping: the daily cleanup job closes an open review as
  rejected once its source path has been missing for 7 days, bounded to 500 paths
  per run and audited as `review.reaped_unresolvable`. The row and its reason are
  retained; nothing is deleted and reviews whose evidence still exists are
  untouched. Only an unambiguous not-found closes a case, so an unreadable mount
  never empties the queue.

### Added

- ADR-0076 WavPack source support: `wv` is accepted release audio beside `mp3`,
  `flac`, `m4a`, `ogg`, `opus`, `wav` and `dsf`. A `.wv` file is verified and
  normalized to the stored MP3 320 kbps / 48 kHz profile like FLAC and WAV, and
  the `wavpack` probe codec classifies as verified lossless so a WavPack arrival
  upgrades a lossy incumbent and ties another lossless rip.
- ADR-0077 source-format coverage: `aac`, `aif`/`aifc`/`aiff`, `alac`, `ape`,
  `dff`, `m4b`, `mka`, `oga` and `wma` join the shared accepted-source list.
  Each decodable source is verified and normalized to the stored MP3 320 kbps /
  48 kHz profile; DFF/DST is DSD, multichannel is downmixed to stereo, WMA Voice
  is rejected as non-music content, and VOB/video remains outside the audio list.
  No `media_format`, OpenAPI or migration change. WavPack is unchanged and was
  verified against ADR-0076 rather than re-implemented.

### Changed

- ADR-0080 duplicate placements: a canonical Track can now be placed in a Release
  at most once. Previously the duplicate workflow only ran when two files claimed
  the same `(disc, position)`; a file resolving to a Track already present in the
  Release at a *different* position silently added a second placement, inflating
  the tracklist. Both membership write paths now return the existing placement and
  report the duplicate as reused, while the existing quality decision still runs
  first so better audio still replaces the preferred asset.

### Fixed

- ADR-0079 spoken-word exclusion: audiobooks and radio plays no longer enter the
  music catalog. `m4b` is removed from the accepted source extensions, and a
  release whose release title, track title or genre tag identifies spoken word
  (for example `Unabridged`, `(Abook)`, `Hörspiel`, `Hörbuch`, `Radio Play`,
  `Spoken Word`, genre `Speech`) is skipped with an `ingest.spoken_word_skipped`
  audit row and reported as `content_excluded`. The operator's files are not
  deleted and no review case is opened. Duration is never used, so long-form
  music such as ambient albums and DJ mixes is unaffected.
- ADR-0078 junk source deletion: a source track whose audio does not decode
  (`audio_invalid`), whose format is outside the accepted set
  (`media.unsupported`), whose conversion failed terminally
  (`media.tool_failed`) or that is zero bytes is now deleted from the drop
  instead of opening a review case that no operator action can resolve. Each
  removal writes an `ingest.junk_source_removed` audit row carrying the reason and
  path, and the track is reported as `Rejected`. Every other outcome (missing
  metadata, identity conflicts, title rules, a changed or missing source) still
  behaves exactly as before.

### Fixed

- ADR-0067 drop janitor drop resolution: the per-volume `drop_janitor` schedule
  is now seeded with the `dropDirectory` the volume's `auto_ingest` watcher
  actually scans, and a janitor payload that omits `dropDirectory` defaults to
  that watcher drop at run time (ADR-0081, correcting the ADR-0067
  implementation). Previously the schedule was seeded with the hardcoded
  `incoming` default, so a watcher on `complete` left the janitor auditing
  `skipped=drop-missing` forever and classifying nothing. An existing schedule
  whose pinned directory no longer exists is repointed once to the watcher's
  directory and audited as `ingest.janitor.repoint`; a configured directory that
  exists is never overwritten. No schema or contract change.
- ADR-0080 duplicate placements no longer inflate release tracklists; the existing
  duplicate workflow now applies to them.
- ADR-0078 decode verification now maps the audio stream only. A damaged embedded
  cover picture previously failed the decode check and marked a perfectly
  decodable track as `audio_invalid`; ten such files were found on the production
  installation (audio decoded cleanly with the picture stream excluded).
- ADR-0068 DSF/DSD ingestion failed on real DSD64 files with
  `media.output_invalid`: the conversion was correct but the reported duration
  moved further than the 750 ms window (measured 1214 ms on a 4-minute track) due
  to the DSD-to-PCM filter and MP3 encoder padding. DSD sources now use a 3000 ms
  window (ADR-0076); every other source keeps the strict 750 ms guard.
- ADR-0077 lossless lineage: ALAC and APE now record `verified_lossless`, and
  uncompressed AIFF/PCM and WMA Lossless classify as lossless. Previously ALAC
  was tier 2 but recorded `verified_encoded`, and APE recorded `unknown`, so a
  repeated lossless import could look like an upgrade against the stored MP3.
- ADR-0077 long-form bounds: decode and normalize subprocess timeouts now scale
  with the probed duration under hard caps, so a legitimate long M4B/MKA
  audiobook or large DSD transfer is not rejected solely by the fixed 120 s /
  300 s wall-clock bounds. Short tracks keep the previous tight bounds.

## 1.8.0 — Artist merge, Track metadata editor, drop janitor, DSF ingest and the administrative surface (2026-12-13)

### Added

- ADR-0074 Artist merge: `POST /api/v1/admin/artists/{artist_id}/merge/preview`
  returns both Artists' Release lists and title/year pairing suggestions;
  `POST /api/v1/admin/artists/{artist_id}/merge` performs the explicit mapping,
  quality-aware Track consolidation, addition placement, full reference/state
  transfer and hard delete; `GET /api/v1/admin/artist-merges` and
  `GET /api/v1/admin/artist-merges/{merge_id}` expose the persisted one-way
  report. Migration `0104` adds the bounded report table. The source Artist and
  absorbed Releases are hard-deleted with no redirect.
- `GET /api/v1/admin/reviews` now also returns `reasonCounts` (open cases by
  reason across the whole queue) and `openTotal`, and documents its `limit` and
  `cursor` parameters. `POST /api/v1/admin/reviews/bulk-delete` removes 1–100
  selected open cases, deletes a linked canonical Track through the ADR-0048
  cascade and reports Releases that now fail the persisted-observation
  completeness test (migrations 0101 queue indexes and 0103 evidence link;
  ADR-0072 — Accepted 2026-12-12).
- The catalog report adds `tracksWithoutPreferredAsset` so a zero
  `unknownDurationTracks` cannot hide Tracks with no preferred asset.
- `GET /api/v1/admin/reports/releases/missing-artwork` and
  `GET /api/v1/admin/reports/artists/missing-artwork` list owners with no current
  primary artwork, with cursor paging, a page count (not a catalog-wide total)
  and CSV (ADR-0054, ADR-0066).
- `GET /api/v1/admin/configuration` returns a redacted, read-only environment
  projection. `GET /api/v1/admin/doctor` runs bounded connectivity and
  configuration checks (database, migrations, clock, storage, jobs, SMTP,
  providers, compatibility and environment warnings) with remediation
  (ADR-0073 — Accepted 2026-12-12).
- Migration 0102 gives existing administrators an in-app warning notification
  subscription by default, and every account created through an invitation receives the
  same default. Security-relevant authentication events and capability/session
  changes now publish notifications; no secret or contact address is included
  (ADR-0073 — Accepted 2026-12-12).
- The Jellyfin-compatible surface adds `/Users/Public` and `/System/Info`,
  accepts `Authorization: MediaBrowser …, Token=…`, and records presence without
  a verified duration (ADR-0071 — Accepted 2026-12-12).
- `POST /api/v1/admin/accounts/{account_id}/invitations` re-issues a one-time
  enrollment invitation for an existing account that was provisioned but never
  enrolled (ADR-0070). The account row, display name and capability grants are
  unchanged; the operation supersedes any still-pending invitation so exactly
  one live token exists, copies the account's current capabilities onto the new
  invitation projection, and records `account.invitation_reissue` in the
  operations audit. It requires `admin_accounts` plus a recent interactive
  authentication and answers `409 sign_in_path_exists` for an account with a
  verified contact, passkey or linked identity, and `409 account_not_active`
  for a disabled account. Additive under `/api/v1`; no stored-schema change.
- Full Track metadata editing (ADR-0069, migration `0100`): `PUT
  /api/v1/admin/tracks/{track_id}` now accepts optional Track fields (`title`,
  `sortTitle`, `comment`, `bpm`), a Release Membership placement correction and
  a Release-context correction in one revision-checked transaction. Track detail
  responses expose the new Track fields and each membership's Release year,
  revision and main Artist. `GET .../tags` returns the deterministic ID3-style
  projection, and `POST .../tags/write` performs a verified `ffmpeg` stream copy,
  publishes a new content-addressed media asset revision, makes it preferred and
  retains the previous asset. Track field locks now include `sort_title`,
  `comment` and `bpm`.
- DSF (DSD) source conversion (ADR-0068): `.dsf` joins the bounded release
  audio extension list, so manual ingestion, automatic ingestion, the
  per-release audio count and the drop janitor all recognize it. The existing
  `ffprobe` plus bounded-decode inspection verifies it and normalizes it to the
  stored MP3 320 kbps CBR/48 kHz profile; the four DSD codecs are classified as
  verified lossless for preferred-audio comparison. No schema, OpenAPI or
  stored-format change; existing MP3/FLAC/WAV/M4A/OGG/Opus behavior is
  unchanged.
- Drop janitor (ADR-0067, migration `0099`): an automatic-ingest child writes a
  hidden `.melodee-processed.json` receipt recording the directory signature,
  job, per-file digest and disposition; a per-volume `drop_janitor` job
  classifies every drop directory and, only in owner-enabled enforce mode,
  reclaims receipt/ledger-verified residue through the existing `.consumed`
  mechanism. Report-only is the default and deletes nothing; every action is
  audited as `ingest.janitor`; the ADR-0066 artist-artwork harvest runs before
  reclaim; a corrupt receipt or unresolved digest fails closed.

### Changed

- Native authenticated stream activity refreshes Now Playing presence without
  creating a listening play. OpenSubsonic `submission` parsing accepts `false`,
  `0` and `no` case-insensitively and merges form-encoded POST parameters.
  Presence reads fall back to the grace window when the Track duration is
  unknown (ADR-0071 — Accepted 2026-12-12).

### Fixed

- Embedded-tag parsing now recognizes the release year when `ffprobe` reports it
  under a raw ID3 frame key instead of a semantic name: `TYER` (ID3v2.2), `TYE`
  (v2.3), `TDRC` (v2.4) and the original-release variants `TDOR`/`TORY`. Raw
  `TRCK` and `TPOS` frame keys are recognized as Track/disc evidence in the same
  way. A raw key whose value does not parse is still reported in `invalid` and
  never fabricates a year. Release discovery also accepts the release directory's
  `[YYYY]` prefix as the weakest year candidate, after CUE `REM DATE`, NFO and
  embedded tags; it is applied with `.or()` so it neither overrides stronger
  evidence nor creates a `release_year` contradiction. Sources that previously
  opened `source.incomplete` for a missing year can now publish. This affects
  future ingestion only: existing review cases are not closed by the fix.



## 1.7.0 — Legacy artwork capture and fair bounded scans (2026-12-11)

### Added

- Automatic ingestion attaches artist artwork and legacy gallery imagery
  (ADR-0066): a watcher-created ingest job attaches the resolved release's
  main-artist artwork from a conventional `artist.jpg` or a numbered band
  photograph (`band.jpg`, `band01.jpg`, `Band 02.jpg`) in the candidate's own
  tree or the cover roots' direct children. The first verifiable candidate
  becomes the Artist's `primary` artwork when the Artist has none — so it
  renders instead of the placeholder — and every recognized conventional
  photograph is additionally imported as `additional` gallery imagery,
  bounded and deduplicated. Discography drops like `Monstrosity (USA)` — band
  photographs beside the album directories — give the artist its images during
  ingestion. Migration `0098` narrows the role-agnostic current-artwork
  uniqueness index to the primary role so additional gallery imagery can
  accumulate (the ADR-0054 role model). Outcomes are audited as
  `ingest.artist_artwork`/`ingest.artist_gallery`; attachment stays
  best-effort and manual ingestion is unchanged.

### Changed

- Automatic ingestion scans are fair and bounded (ADR-0055): each scan emits
  the candidates it finds within its budget and continues on the next cycle,
  replacing the former all-or-nothing scan that a growing tree could exceed.
  Scan audits and logs gain the bounded-scan counters.

### Fixed

- Multi-disc releases pick up their release-root artwork during ingestion
  (ADR-0065): a watcher-created ingest job now carries the candidate's
  ancestor directories within the drop, and automatic cover detection looks
  for a conventional cover file among their direct children when the
  candidate's own tree has none — so `cover.jpg` beside `Disc 01`/`Disc 02`
  becomes the Release's `auto_ingest` artwork instead of the Admin UI
  not-found placeholder. The search is bounded to direct children (a sibling
  release's nested artwork is unreachable), every candidate keeps the full
  verification floor, and manual ingestion is unchanged.
- Auto-ingest cleans up fully ingested release directories: after a watched
  directory is consumed, the watcher also consumes ancestor release directories
  whose remaining subtree holds no audio or video, through the same guarded
  rename-into-`.consumed`-then-delete mechanism, so multi-disc releases
  (`<release>/Disc 01`, `<release>/Disc 02`, artwork at the release root) no
  longer leave artwork-only residue in the drop (ADR-0064). Cleanup is bounded
  and fail-closed: it stops at the first ancestor that still holds media (so
  pending discs and video-only material keep their directories), never follows
  symlinks, never consumes the drop root, and never blanket-deletes the drop
  tree shared with other inbound utilities. The `ingest.auto.scan` audit entry
  and scan log gain `ancestorsRemoved`, `ancestorsDeferred`, `pruneFailed` and
  `pruneReason`.

## 1.6.0 — Artist Relationships and deterministic relationship-aware discovery (2026-12-10)

### Fixed

- Quality comparison is lineage-aware: a normalized lossless asset is scored at
  the canonical post-normalization profile, so a re-imported lossless file ties
  the incumbent instead of always displacing it (ADR-0056, migration 0093).
- ADR-0056 `merge` and `replace` routes count `tracks_reused` and, where
  applicable, `assets_created`; auto-ingest can therefore consume a drop
  resolved by merge or replace instead of leaving it in `incoming/`.
- `swap_preferred_asset` verifies `AttemptFence` inside its transaction. A
  successful swap records the MQS assessment and best-effort fingerprint
  evidence for the new preferred asset.
- Variant quarantine returns filesystem errors; a failed move keeps the source
  in the watched tree and opens `ingest.variant_quarantine_failed` rather than
  auditing a false "whack".
- End-of-release additions compute `MAX(position) + 1` inside the write
  transaction under an advisory lock, preventing `MembershipPositionTaken`
  races between concurrent appends.
- A unique compatible exact-byte owner now short-circuits through
  `ensure_membership`, reports `TrackAction::Reused`, and skips publication,
  `quality::record` and `fpcalc` (ADR-0018-C08).

### Added

- ADR-0059 (migration 0093 quality support): a same-slot higher-quality
  re-ingest upgrades `preferred_asset_id` through the fenced, audited quality
  path; ties and lower-quality arrivals keep the incumbent, and an active
  editorial asset lock suppresses the upgrade.
- ADR-0060 (migration 0094): `media_asset_source_digest` records verified
  pre-normalization source digests against the committed asset. Non-MP3
  re-imports with identical bytes reuse the asset without full decode or
  FFmpeg normalization; semantic identity is still required.
- ADR-0061 (migration 0095): `melodee_canonical_track_key` and the generated
  `track.canonical_title_key` fold conservative remaster/reissue/bonus
  decoration while preserving live, acoustic, remix, demo, instrumental, edit
  and numbered-part variants. The key is internal and never appears on the wire.
- ADR-0062 (migration 0096): extended `melodee_canonical_release_key` handles
  bracketed and dash-separated edition suffixes; creation-time resolution folds
  a decorated later-year reissue forward (D2b) and stores the clean studio title
  with a `release.title_normalized` audit record (D3).
- ADR-0063 (migration 0097): `artist_relationship` and
  `artist_relationship_evidence` persist factual Artist-to-Artist relationships
  with full partial-date `NULLS NOT DISTINCT` uniqueness (excluding mutable
  `ended`), calendar-date/leap-year validation, canonical ordering for symmetric
  `collaborates_with`, and explicit verification-state merge conflict rules.
- Additive `/api/v1` Artist Relationship endpoints (`listArtistRelationships`,
  `adminListArtistRelationships`, `adminCreateArtistRelationship`,
  `adminUpdateArtistRelationship`, `adminDeleteArtistRelationship`) with
  `admin_catalog` capability enforcement, `catalog.admin.read`/`write` scopes,
  and `operations_audit` records.
- Centralized deterministic bounded 1-hop relationship-aware Artist search in
  `store::query` (`search_artists_page` and `search_artist_ids_ranked`), shared
  by Native `/api/v1/search`, OpenSubsonic `search3`, and Jellyfin `MusicArtist`
  search, with an explicit canonical-identity alias scope allowlist (`ingestion`,
  `canonical`, `historical`, `editorial`, `musicbrainz`).
- Administrative Artist deletion (`store::deletion::delete_artist`) removes
  `artist_relationship` rows touching the deleted Artist without modifying any
  surviving Artist's releases, artwork, metadata, or listener state.

### Changed

- `scripts/ops/fold-duplicate-releases.sh` partitions added-track numbering by
  disc and emits `REPLACE-CANDIDATE` rows for better loser audio so operators
  can execute preferred-audio correction through the Track merge/correction API.
- ADR-0059 amends ADR-0018/ADR-0056 and ADR-0062 amends ADR-0058; reciprocal
  amendment links are recorded. ADR-0063 refines ADR-0007 and adds five `MINOR`
  `/api/v1` relationship operations (222 paths, 275 operations, 114 admin, 331
  schemas).

## 1.5.2 — Canonical release identity with edition-suffix folding — NOT PUBLISHED

### Added

- ADR-0058: release identity now matches on an edition-stripped canonical
  title key (migration 0092). Remaster/deluxe/year/catalog-number variants
  of the same album resolve to the canonical release instead of creating
  duplicate release rows; each fold is audited (`release.edition_folded`).
  Performance markers (live, acoustic, unplugged) are never folded, and the
  year, artist and kind guards remain binding.
- `melodee_asset_quality_score()` collapses the ADR-0056 quality order into
  one comparable bigint for quality-based resolution.
- Operator script `scripts/ops/fold-duplicate-releases.sh` folds existing
  duplicate release groups (dry-run by default, `--apply` to execute,
  idempotent, single transaction, audited).

## 1.5.1 — Release metadata and stale test correction — NOT PUBLISHED

### Fixed

- Updated the Auth UI contract-baseline metadata and integration reviewed-contract
  digest to the current 1.5.x artifact.
- Updated the CLI lockfile to remove the yanked `serde 1.0.229` pin.
- Corrected the stale ingest test to assert ADR-0056 auto-resolution and
  idempotent re-ingest instead of the superseded ADR-0052 review behavior.

No API surface change.

## 1.5.0 — Now Playing and account profiles — NOT PUBLISHED

### Added

- `GET /api/v1/admin/now-playing` (`adminNowPlaying`, capability
  `admin_reports`) returns one row per account/device whose Track is still likely
  playing, with canonical Track, account, device, protocol, position, verified
  duration and expected end. The endpoint is instance-wide and administrative.
- `playback_presence` (migration 0091) keys ephemeral presence by account/device.
  It is overwritten by the next playback and expires by inference; it is not a
  listening fact.
- OpenSubsonic `scrobble` with `submission=false` records presence, and
  `getNowPlaying` now returns the caller's active sessions. Jellyfin
  `POST /Sessions/Playing` records presence and `Stopped` records the play and
  clears it.
- `GET /api/v1/profile` returns the authenticated account's own profile:
  account summary, all-time favorites/ratings/dislikes/pins and qualified-play
  counts, a 30-day statistics window, recent plays, active sessions,
  compatibility credentials and now-playing presence. It is interactive-only.
- `GET /api/v1/admin/accounts/{account_id}/profile` returns the same aggregate
  for any account under `admin_accounts` and marks `isSelf` when the caller is
  the target. Contact addresses and credential secrets are never returned
  (ADR-0057).

### Changed

- Jellyfin `/Sessions/Playing` no longer records a completed listening event on
  start; only `/Sessions/Playing/Stopped` does. A scrobble start notification
  (`submission=false`) likewise never creates a `listening_event`.

## 1.4.9 — Auto-resolution of membership variant conflicts — NOT PUBLISHED

### Changed

- Membership slot variant conflicts are resolved by identity-first routing instead
  of opening human review cases, with every decision audited (ADR-0056).

## 1.4.4 — Release completeness observation and Reports view — NOT PUBLISHED

### Added

- `source_observation` (migration 0089): the pipeline persists the observed
  intended track count per ingestion source and links the resolved release;
  the administrative FK cascades with ADR-0048 deletions.
- `GET /api/v1/admin/reports/completeness` with JSON and CSV output
  (ADR-0053).

## 1.4.3 — Membership slot variant conflicts enter review — NOT PUBLISHED

### Changed

- An ingest observation whose membership slot `(release, disc, position)` is
  held by a different canonical Track now opens an
  `ingest.membership_variant_conflict` review case before publication, instead
  of failing the job with `store.membership.position_taken` until attempts are
  exhausted. A resolved case subsumes the observation: the incumbent
  membership stays authoritative and no Track, asset or membership row is
  created (ADR-0052).

### Added

- `store::ingest::membership_occupant` slot point-read used by the pipeline
  pre-check.

## 1.4.2 — Auto-ingest waits for write quiescence — NOT PUBLISHED

### Changed

- The auto-ingest watcher enqueues a release directory only after its content
  signature is observed unchanged across two consecutive scans (ADR-0051).
  Directories that are still being written are deferred instead of ingested
  mid-copy; consumption rules are unchanged. Migration 0088 records the last
  observed signature (`auto_ingest_album_state.seen_signature`).

## 1.4.1 — Ingest effect reporting no longer fails committed runs — NOT PUBLISHED

### Fixed

- A run that committed valid per-track effects and also opened review cases
  terminated `review_required`; the `ingestion_effect` terminal-outcome check
  rejected that value, so the effect write failed after the domain commit and
  the job (and its retries) died with `store.database`, leaving committed
  releases and unconsumed drop entries. Migration 0087 accepts the truthful
  terminal disposition.
- An effect already owned by a prior attempt (EffectConflict) now completes a
  retry idempotently instead of returning a permanent failure.

## 1.4.0 — Administrative deletion, account avatars and uptime — NOT PUBLISHED

- Adds `DELETE /api/v1/admin/artists/{artist_id}` (optional `deleteReleases`),
  `DELETE /api/v1/admin/releases/{release_id}` (optional `deleteTracks`) and
  `DELETE /api/v1/admin/tracks/{track_id}`. Deletion is transactional,
  reference-aware and returns a count report; the reserved system Artist is
  protected, and shared Tracks are detached rather than deleted.
- Adds `PUT /api/v1/admin/accounts/{account_id}` and
  `POST|GET|DELETE /api/v1/admin/accounts/{account_id}/avatar`. Account avatars
  reuse the storage-backed artwork pipeline (migration 0086) and are gated by
  `admin_accounts`; they are never served from the public artwork route.
- Adds `startedAtMillis` to `GET /healthz` so the Dashboard and System Status can
  report time since the API process started.
- Automatic ingestion: `MELODEE_AUTO_INGEST_DELETE_VIDEOS` (default `true`)
  deletes video files from a watched drop folder that also contains music; a
  folder with videos and no music anywhere beneath it is ignored.
- The URL major remains `/api/v1`; existing operations are unchanged.

## 1.3.3 — Auto-ingest scan bounds raise — NOT PUBLISHED

- Raises `AUTO_INGEST_MAX_ALBUMS` from 200 to 1000 and `AUTO_INGEST_MAX_ENTRIES`
  from 20,000 to 200,000 per watcher scan. A 200+-release drop previously failed
  the whole scan with `job.scan.limit`; operator-scale drops now scan in one
  pass while the runaway guard remains.
- No contract-surface change over 1.3.2.

## 1.3.2 — Operational job-concurrency knob — NOT PUBLISHED

- Adds `MELODEE_JOB_MAX_SLOTS` (1-32, default 4): the process-local ceiling on
  concurrently running background job attempts, wired through the worker
  supervisor and forwarded by Compose. The durable `job_limit_revision`
  global/per-kind/per-resource ceilings still apply and must be raised together
  with this knob for deployments that need more concurrent ingestion.
- No contract-surface change; version metadata only.

## 1.3.1 — Sibling inbound topology and deployment identity — NOT PUBLISHED

- ADR-0047: the inbound root is the sibling of the volume mount
  (`/media/inbound` next to `/media/library`); the library root contains only
  managed storage.
- ADR-0046: proxy-front edge mode with an external TLS terminator.
- `MELODEE_API_UID`/`MELODEE_API_GID` parameterize the API container identity
  (default 999) so deployments can share storage ownership.

## Unreleased — random eligible Tracks (additive to the 1.3.0 candidate)

Governing records: [ADR-0016](../design/ADR/0016-ecosystem-versioning.md) for the
additive contract change, [ADR-0043](../design/ADR/0043-instance-wide-statistics-surface.md)
(Proposed) for the instance-wide statistics surface, and
[ADR-0042](../design/ADR/0042-entity-dislikes-and-pins.md) for the account-scoped
dislike and genre-exclusion policy reused by selection.

### Random eligible Track surface

- New authenticated `GET /api/v1/tracks/random` (`randomTracks`) returns up to
  `limit` distinct Tracks (1–100, default 50) in uniformly random order as
  `PageTrack` (`{"items": [...]}`), with no `nextCursor`.
- Eligibility matches automatic playback: a playable preferred asset, no
  caller-excluded canonical genre, and no caller dislike when
  `excludeDisliked=true` (default). Optional canonical `genre` (exact match) and
  inclusive Release `fromYear`/`toYear` filters narrow the set. Unknown genre,
  malformed parameters and inverted year ranges return `400` with the stable
  `Error` envelope.
- Authorization is the same as `GET /api/v1/playback/autoplay`: bearer or cookie
  authentication and the `listener.read` automation scope. The caller's own
  `favorite` flag is joined in one batch query, and responses set
  `Cache-Control: no-store`. `{ "items": [] }` is valid.
- Selection samples a bounded set of random Track primary-key ids, applies
  eligibility to that set, and reorders the bounded result. It avoids a full
  `ORDER BY random()` catalog sort and caps sampling at four attempts.
- The static `/api/v1/tracks/random` route is registered before
  `/api/v1/tracks/{track_id}`, with tests covering validation, account-scoped
  exclusions, genre/year filters, no duplicates, the limit bound, empty sets,
  route ordering, repeated-call variation and the `401`/`403` boundaries.
- New authenticated `GET /api/v1/stats/catalog` (`catalogStatistics`) returns
  instance-wide `CatalogStats` totals for the desktop dashboard: active
  `artists`, `releases` and `tracks`, the sum of known preferred
  `totalDurationMs`, and the count of qualified live `plays` across every
  account. Only `listening_event` rows with `qualification = 'qualified'`
  count; imported summaries and legacy cumulative counters are excluded.
  Authorization is the `listener.read` automation scope, and the response is
  `no-store`. See [ADR-0043](../design/ADR/0043-instance-wide-statistics-surface.md)
  for the exposure and ADR-0014 coverage-metadata decisions that remain open.
- OpenAPI 1.3.0 (feature candidate) grows additively to 214 paths / 259
  operations / 305 schemas; consumer copies and generated bindings are
  re-vendored. Not published and not production-qualified.

## 1.3.0 — Catalog detail listener state — NOT PUBLISHED

Governing records: [ADR-0039](../design/ADR/0039-entity-artist-release-listener-state.md),
[ADR-0041](../design/ADR/0041-portable-entity-listener-state.md) and
[ADR-0042](../design/ADR/0042-entity-dislikes-and-pins.md).

### Additive detail surface

- `GET /api/v1/artists/{artist_id}`, `GET /api/v1/releases/{release_id}` and
  `GET /api/v1/tracks/{track_id}` now include a `listenerState` object with the
  authenticated caller's `favorite`, `rating` (1–5 or `null`), `disliked` and
  `pinned` facts. The shape is identical on all three details.
- All three routes remain authenticated native routes: anonymous requests receive
  the existing `401 unauthenticated` envelope and no listener state is exposed.
  The account is derived only from the bearer token or session cookie.
- The store now reads the four facts once per detail request through shared
  Track/Artist/Release state readers; the listener-state routes use the same
  readers instead of handler-local SQL. Existing favorite, rating, dislike, pin
  and `/listener-state` routes are unchanged.
- OpenAPI advances additively to `1.3.0` with one `ListenerState` schema used by
  the three detail responses (212 paths, 257 operations, 304 schemas). Consumer
  copies and generated bindings are re-vendored. Not published and not
  production-qualified.

## 1.2.0 — Dynamic Playlist feature candidate — NOT PUBLISHED

Governing records: [ADR-0005](../design/ADR/0005-dynamic-playlist-management.md),
[ADR-0020](../design/ADR/0020-dynamic-playlist-definitions-and-authority.md),
[ADR-0021](../design/ADR/0021-bounded-dynamic-playlist-evaluations.md),
[ADR-0022](../design/ADR/0022-community-rating-membership.md) and
[ADR-0023](../design/ADR/0023-dynamic-playlist-interchange.md).

### Definition model and lifecycle
- Additive migrations 0079–0082 add immutable `management_scope`, `is_active`
  and the explicit `result_order`/`result_max_tracks` policy; existing rows keep
  `personal`, active and a null legacy policy.
- Personal and catalog definition routes with server-derived permissions,
  revision-guarded update/activate/retire, bounded filtered keyset lists,
  atomic catalog audit of field names (never query text), and native-route
  prohibition of catalog mutation.
- New definitions require an explicit policy; legacy null-policy definitions
  keep the title-ordered detail path and receive `409 result_policy_required`
  from bounded-session operations and protocol adapters.

### Evaluation sessions and privacy
- Materialized `playlist_evaluation` headers/items and a short admission budget:
  fixed 15-minute lifetime, 5 live/200 global, 10 stored/400 global, page 1–100,
  candidate SQL 3 s, build 5 s, page 1 s.
- Server-seeded stable random order, canonical dedup before cap, `maxTracks+1`
  candidate for `hasMoreMatches`, frozen titles/durations and current
  availability, strict base64url cursors and idempotent cancellation.
- Canonical merge/split invalidates affected frozen sessions with
  `evaluation_catalog_changed`; definition writes invalidate with
  `evaluation_definition_changed`; media loss keeps `available=false`.
- `community.has_rating`, current-account consent and a privacy epoch;
  withdrawal/disable invalidates older community pages.
- Compatibility adapters reuse one account/source/mode evaluation and compute
  bounded list summaries without allocating sessions; dynamic entry mutation is
  rejected explicitly.

### Interchange
- `melodee-dynamic-playlist/1` definition export, complete
  `melodee-playlist-snapshot/1` snapshot export from one frozen session, and
  strict convert/review/apply for the three documented legacy SQL/draft forms.
- Normalized import plans (10 minutes), required acknowledgements, explicit
  create/noop/conflict/replace/copy, durable source mappings with retirement
  tombstones, idempotent receipts and atomic apply.
- Legacy C# SQL is never executed; only the documented token sequences convert.

### Contract
- Additive OpenAPI 1.2.0 operations for definition/lifecycle, preview,
  evaluation, snapshot, import/export and community consent, with regenerated
  Admin UI/CLI/website consumers. Not published and not production-qualified.

## 1.1.0 — independent-audit corrective candidate — NOT PUBLISHED

### Dynamic Playlist implementation planning (2026-12-05)

- Added Proposed API ADRs ADR-0020–ADR-0023 under the canonical root
  [ADR policy and complete index](../design/ADR/README.md): definition/lifecycle and
  authority, bounded evaluation sessions, consent-based community rating
  membership, and definition/snapshot interchange.
- Added the detailed cross-component
  [phase plan](../design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md), including
  C# example conversions, complete Admin UI management and mandatory tests.
  These are proposals and planning only; no runtime, schema, contract or
  release-version change is implemented by this documentation change.

### Curated charts

- New read-only `GET /api/v1/charts` and `GET /api/v1/charts/{slug}` expose
  visible editorial charts: ranked releases with the printed artist/album, the
  linked Release when one exists, and its artwork. The `chart`/`chart_item`
  tables mirror the legacy curation model; hidden charts are never listed.

### Listener artwork delivery

- New `GET /api/v1/artworks/{owner_kind}/{owner_id}` serves the current 500px
  variant for an artist, release, track or playlist, so a listener client can
  render a cover from an entity id without the administrative artwork inventory.
  Device credentials may read artwork with `catalog.read`; private playlist
  artwork keeps its owner/public/share rule.
- A valid owner with no registered artwork now receives the built-in Artist,
  Release/Track or Playlist placeholder with a strong ETag instead of `404`; an
  unknown owner and a private playlist the caller may not see still return `404`.
  The stable owner URL revalidates after five minutes so a newly uploaded cover
  becomes visible.
- OpenSubsonic `coverArt` values are now requestable owner ids (Release for
  albums/songs, Artist for artists) and compatibility image requests map an
  arbitrary `size`/`maxHeight` to a stored 100/250/500 derivative. A missing
  cover redirects to the placeholder instead of failing the client image load.

### Corrective implementation (2026-12-02)

- Storage: every media, artwork, passkey and probe read resolves through the
  descriptor-relative no-follow boundary; ARM64 uses `libc::O_NOFOLLOW`; inbound
  discovery walks parent components without following symlinks.
- Canonical identity: a digest proves bytes, not recording identity. Exact-byte
  reuse requires a matching canonical identity; conflicts enter review, and a
  reviewed distinct Track may reference the same verified object with independent
  listener state and preferred assets. Reclamation and moves are reference-aware.
- Durability: exact-byte membership commits are fenced; grace-window success is
  no longer overwritten; one-time recovery, device, magic-link, passkey and
  invitation finalization is atomic.
- Authorization: administrative capability gates run before body extraction;
  account/storage/diagnostics administration is interactive-only; principal
  capabilities intersect credential scopes; destructive operations require recent
  interactive proof; all native listener and MQL reads are scope-classified.
- Authentication: retired contacts are excluded from every usable-path, admin,
  notification and bootstrap count; last-path removal is serialized; device
  attempt budgets, anonymous admission (including trusted-proxy sources) and
  JWKS forced refreshes are bounded.
- Contract: request compatibility restored for device approval, prune bodies and
  legacy Track UUID cursors; search `type`/`cursor` and the session response are
  documented. `Search.nextCursors` and the TrackDetail credits, memberships,
  membership total, truncation state and revision remain required response
  guarantees because the runtime always serializes them. AutomationScope remains
  the 12-value remediation vocabulary. The URL major remains `/api/v1`; this is a
  MINOR contract bump, not a published or production-qualified release.
- Edge/operations: production HSTS is repeated in every location-level
  `add_header` context; request ids reach API access logs; production debug
  `eprintln!` telemetry is removed; duplicate mail-delivery instrumentation is
  removed; test credentials are compiled out of release artifacts.
- Provenance: one component build-context hashing algorithm is shared by
  `candidate.py` and `provenance.py`, with `.dockerignore`-accurate paths.

### Owner-testing remediation (2026-12-03)

- Ingest: `fpcalc` can emit a complete JSON fingerprint and still exit non-zero
  after a benign trailing MP3 decode warning. A complete payload with a positive
  duration is now accepted as evidence; a non-zero exit without a usable payload
  remains `media.unsupported`. This restores duplicate-detection evidence for
  ordinary MP3 assets.
- Ingest: an incomplete source no longer fails as an opaque permanent job. The
  handler creates the operation, records an open review case with the missing
  required fields, and writes the field list into the audit detail. The job still
  fails because the source cannot publish without fabricated metadata.
- Tests: a media regression covers the MP3 trailing-decode case; the bounded
  manual review recording is exercised on the live development stack.

### Post-ingest drop consumption (2026-12-04)

- Ingest: the automatic-ingest watcher now clears a watched drop directory once
  its ingest job has committed one Track for every audio file discovered
  beneath it. The next scan moves the directory into the hidden
  `incoming/.consumed/` area and deletes it. The service user must be able to
  write the copied tree; one it cannot write is kept and reported with
  `consumeReason=job.source.permission` instead of being partially deleted.
  Empty parent directories left by a consumed nested release are pruned.
  Review, rejection and partial-publication runs keep their source in the drop
  for the operator. The
  consumed path's scan state is forgotten so a later re-drop is discovered
  again. Manual ingestion is unchanged and still leaves its selected source in
  place. The ADR, operations guide and the scan audit detail
  (`removed/deferred/consumeFailed/consumeReason/purged`) record the behavior.

### Troubleshooting logs (2026-12-04)

- Logging: every request now carries a validated or minted `x-request-id` and a
  request-scoped `http_request` span, so handler warnings and errors can be
  joined to the access line without logging headers or bodies.
- Jobs: the runner logs `job claimed` and `job finished` with `kind`, `attempt`,
  `owner`, `state`, `reason`, `terminal_failure` and `elapsed_ms`; terminal
  failures log at `error`, retries/cancellation at `warn`, and lease loss logs
  the job identity instead of failing silently.
- Ingest: completion logs `source`, `tracks`, `reviews`, `terminal` and elapsed
  time; rejections, incomplete sources and pipeline failures log the stable
  reason (and missing fields); the auto-ingest watcher logs a scan summary when
  it enqueues or consumes work and warns with `consumeReason` when consumption
  fails. Idle scans stay quiet.
- Documentation: the operations runbook and API deployment/development guides
  list the fields and example commands for joining request, job and ingest logs.

### ADR governance and numbering (2026-12-04) — superseded 2026-12-05

> Historical entry. The per-component routing and next-free-number-per-directory
> rule it describes were replaced by the single flat `design/ADR/` global
> sequence and one index on 2026-12-05. See the root `CHANGELOG.md` ADR
> governance migration entry and `design/ADR/README.md`.

- Renumbered the session-refresh decision record from a duplicate "ADR 0008"
  to [ADR-0017](../design/ADR/0017-session-refresh.md); ADR-0014 remains
  Statistics and reporting captured at the source. The record content is
  unchanged; `design/IMPLEMENTATION-STATUS.md` now cites ADR-0017. Pre-
  renumbering evidence snapshots that cite "ADR 0008" for session refresh mean
  ADR-0017; historical evidence files are preserved unmodified.
- Extended the ADR index with ADR-0017 and published the shared ADR rules:
  creation triggers, directory routing, next-free-number numbering and the
  `Proposed`/`Accepted`/`Superseded` status vocabulary are defined in the root
  `AGENTS.md` and the root [distribution ADR index](../design/ADR/README.md).
  Component `AGENTS.md` files now require reading the governing ADR indices
  before implementing and recording qualifying decisions in the same change.
- Added two as-built (reconstructed) records pinning implemented behaviour
  against drift: [ADR-0018](../design/ADR/0018-ingestion-pipeline-as-built.md)
  (ingestion stages, job fencing, source bounds, auto-ingest consumption)
  and [ADR-0019](../design/ADR/0019-mql-engine-as-built.md) (MQL grammar, bounds,
  field registry, server-owned account injection, keyset cursors). Both cite
  source, tests, commits and design documents, mark inferred rationale as
  inference, and remain `Proposed` pending owner confirmation. The root
  `AGENTS.md` now also defines the as-built convention and an
  amend-on-contact obligation for undocumented load-bearing areas.
  No API wire behaviour changed.

## 1.0.1 — independent-review remediation candidate — NOT PUBLISHED

### Independent-review remediation (2026-12-02)

- Authentication/authorization: one-time links bound to purpose; automation
  scopes delegated only with the matching account capability and intersected
  with current capabilities at request time; device approval bound to the
  reviewed client and exact scopes; authentication freshness separated from
  token rotation; session inventory by family validity; atomic
  last-administrator protection; per-source/global anonymous admission budgets;
  JWKS cache with bounded rotation refresh; private playlist artwork
  authorization; contact retirement; mail-delivery diagnostics; SSRF
  normalization for mapped/NAT64/6to4/shared ranges.
- Canonical data: merge/split journal restores ratings, dislikes, genres,
  favorites, history, playlist occurrences and locks; primary-Artist identity is
  exact; canonical edits carry revisions/editorial locks; retention prunes
  transient rows while preserving listener history.
- Ingestion/jobs: supervised scheduled maintenance, bounded worker pool,
  cancellation and attempt fencing before publication/commit, subprocess group
  termination, noninteractive tools, stable failure reasons, production
  attempt/effect recording, one inbound root, and terminal SSE events.
- Performance: bounded random selection and native search, materialized
  ingestion rollups with source-change invalidation, chart/export budgets, and
  measured authentication overhead at 40K/150K/550K synthetic Tracks.
- Contract: authoritative artifact updated to 1.0.1 SHA-256
  `78c7410d…` (176 paths / 201 operations / 90 administrative / 246 schemas);
  consumers re-vendored and bindings regenerated.



**Release status:** remediation candidate for the unpublished `1.0.0` baseline.
`1.0.0` is preserved as a tag and is not moved or republished. This candidate is
automatically verified; it is **not published, deployed or production-qualified**.
External qualification remains open.

### Reliability and concurrency

- Scheduler admission now takes a transaction-scoped PostgreSQL advisory lock before
  reading limits and running counts, so concurrent workers and processes cannot
  jointly exceed global, per-kind or resource ceilings. Added a deterministic
  concurrent-PostgreSQL regression test.
- Job handlers move filesystem, hashing, media-inspection, normalization and
  publication work onto the blocking pool; cancellation is carried by a shared
  token. Lease heartbeats continue while a handler blocks, slow subprocesses are
  killed on cancellation, and process shutdown cancels the in-flight job with a
  bounded wait. Added short-lease, competing-worker, slow-subprocess and shutdown
  regressions.
- Storage handles re-verify the live `.melodee-volume` marker before every publish,
  staging cleanup and reclaim, so a lost mount cannot write or delete through the
  underlying mount-point directory. `/readyz` probes live identity with a bounded
  timeout and recovers without a restart.

### Public sharing

- Recipient pagination uses `limit + 1` and opaque composite keyset cursors:
  `(position, entry id)` for playlists and `(disc, position, membership id)` for
  Releases. Multi-disc Releases, duplicate playlist occurrences and exact page
  boundaries are covered.
- A metadata open now starts a bounded, revocable playback-authorization window
  instead of tying streaming to the metadata-use counter. One-use links can play;
  ranges do not consume uses; an exhausted link cannot renew authorization without
  a new metadata open. The recipient view exposes `playbackExpiresAtMillis` and
  entries expose `discNumber`. Cursor and response changes are documented in
  [public sharing](docs/public-sharing.md), the OpenAPI artifact and the
  [downstream handoff](docs/downstream-handoff.md).

### Jobs and release automation

- Terminal job-failure notification is emitted centrally by the runner for every
  handler, only after retry exhaustion or a permanent failure, and is deduplicated.
- Manual release verification checks out the requested tag and fails closed unless
  `HEAD` is exactly that tag's commit; the verified commit drives the container
  revision label and release metadata.

### Documentation and evidence

- Added the [remediation report](design/evidence/implementation/remediation-1.0.1.md)
  with per-finding validation, root cause, implementation, tests and evidence.
- Corrected stale precheck output and module documentation. Publication,
  deployment, production qualification and hosted CI remain external/unauthorized.

## 1.0.0 — initial release baseline (2026-11-30) — NOT PUBLISHED

**Release status:** release baseline prepared and automatically verified. Not
published, not deployed and not production-qualified. S6-04 (historical apply) and
S6-05 (production cutover) remain on HOLD.

**Contract:** native OpenAPI `1.0.0`, URL major `/api/v1`, 159 paths / 183
operations / 76 administrative operations / 214 schemas. The authoritative
artifact SHA-256 is
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`. The reset from
the internal development-era `1.8.0` artifact
(`95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0`) changed only
release metadata; no functional wire-contract change was introduced. See the
[contract comparison](design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md)
and [release-baseline evidence](design/evidence/implementation/release-baseline-1.0.0.md).

### Native API

- Complete versioned native client API under `/api/v1`: capabilities discovery,
  canonical Artist/Release/Track browse and detail, bounded keyset search,
  account favorites, canonical listener state, autoplay candidates, MQL
  validate/execute, playlists, listening history/statistics, user-state
  portability, public shares, notifications, automation credentials and
  capability-gated administration.
- Direct ranged audio delivery with strong validators, explicit immutable asset
  revisions, `If-None-Match`/`If-Range`, and idempotent play-event qualification.
  Streaming and prefetch never create a play.
- Stable error envelope with `X-Request-Id`, bounded pagination, explicit
  authorization/capability errors and a concrete schema on every published
  operation. The served artifact, version header (`X-Melodee-API-Version: 1.0.0`)
  and ETag (`"openapi-1.0.0"`) are asserted against the checked-in artifact in
  both drift directions.
- OpenAPI 3.1 artifact and provenance at `openapi/v1/`; contract comparison and
  source-revision/digest provenance for the reset.

### Canonical catalog and ingestion

- Canonical Artist/Release/Track identity with structured credits, ordered
  membership, exactly one main Release Artist (including the reserved Various
  Artists identity), scoped aliases, external identifiers and merge redirects.
- Duplicate-aware, retry-safe ingestion with bounded local source discovery
  (embedded tags; CUE/NFO/M3U/SFV evidence), conservative billing parsing,
  duplicate/ambiguous review paths, original/reissue/delta/Virtual Release
  convergence, and no invented year or Artist.
- MQS admission and independent metadata/audio assessment, measured source
  lineage, preferred-media selection without lossy re-encoding of existing MP3,
  preserve-existing-MP3 / normalize-to-320-CBR-48 kHz policy, atomic publication,
  Chromaprint fingerprint evidence stored outside the database and full-decode
  verification.
- Normalized PostgreSQL metadata only: no audio, images, thumbnails, attachments
  or other binary objects, including disguised payloads. Multi-volume storage
  with marker identity, placement, atomic publication, recoverable
  copy→verify→switch→reclaim moves and no local fallback when a mount is missing.
- Editorial correction: scoped field/asset locks, review resolution,
  positive/negative match decisions, audited merge/split preserving favorites,
  assets, credits, preferred references, listening events and playlist
  occurrences, conditional Release classification, and versioned correction
  export/import.
- Metadata-provider contracts with validated versioned snapshots, normalized
  cache/budget, circuit administration, artwork acquisition and derivative
  caching. Optional AI-assisted reconciliation remains advisory only.
- Durable jobs with per-type controls, global/resource bounds, leases, fencing,
  retry/cancel/pause, SSE progress and retention; crash-safe publication/commit
  separation.

### Authentication and security

- Digest-only durable sessions with rotating families, replay-triggered
  revocation, distinct expiry failures and disabled-account enforcement.
- Native bearer sessions and a separate browser cookie session boundary
  (ADR-0015): `HttpOnly` cookies, CSRF/origin protection, no JavaScript-reachable
  browser bearer.
- Magic-link, contact verification, recovery, Google linking and native Google
  sign-in with one-time nonce, passkeys (discoverable sign-in, recent-auth
  step-up, labels), device authorization, scoped automation credentials and
  one-time installation bootstrap.
- Administrative account lifecycle with enable/disable, capability grant/revoke,
  session revocation, self-change/last-administrator guards, and immediate
  invalidation of automation credentials belonging to a disabled account.
- Independent security review remains **outstanding**; the internal review
  package is not a substitute.

### Administration

- Capability-gated administrative surfaces for catalog review/correction,
  artwork, storage volumes and moves, jobs/schedules, metadata providers,
  quality/reassessment, reports, backups, accounts, notifications, metrics and
  compatibility credentials.
- Bounded inventories and review evidence, explicit capability/scope
  enforcement, audit events and guard rails against unsafe/self-destructive
  operations.

### MQL, playlists and listener state

- Server-owned MQL/`mql/1`: typed field registry, parser with stable positioned
  errors, bounded complexity, parameterized SQL, server-injected account scope
  and deterministic keyset pages. Clients do not implement MQL.
- Static, dynamic and concert playlists with occurrence identity independent of
  Track identity, ordered entries/sections/notes, revisions, idempotent
  import modes (`create`/`append`/`replace`), revision-bound export, bounded
  unavailable-track marking and optional revisioned artwork.
- Favorites, 1–5 ratings and dislikes as independent canonical facts; playback
  preferences and a closed 129-entry genre registry (128 ID3 + Christmas) with
  controlled aliases; bounded seed-ordered autoplay honoring dislikes and
  exclusions without hiding Tracks from search or explicit playback.

### Listener history and portability

- Account-scoped qualified-play history, recently played Tracks and
  timezone-aware totals/local-day buckets/Track-Artist-Release charts. Duplicate
  delivery is one event; attempts and prefetch are never reported as plays.
- Portable `melodee-user-state/1` export with SHA-256 digest, digest-bound import
  preview/apply plans, conservative conflict handling, bounded resumable apply,
  idempotency receipts, unresolved legacy-reference review and a durable
  `ImportState` job. Historical cumulative summaries stay separate from dated
  event counts.

### Compatibility adapters

- OpenSubsonic 1.16.1 and music-only Jellyfin adapters over the shared canonical
  services with revocable per-device compatibility credentials, ranged audio,
  favorites/ratings, playlists and scrobbling/reporting. Unsupported operations
  and token-auth limitations are documented honestly.
- Named-client qualification remains external.

### Sharing and notifications

- Explicit expiring revocable public shares of one static/concert playlist,
  Release or Track with a one-time 256-bit digest-only token, scope-limited
  metadata and ranged streaming, bounded metadata-open budget and uniform `404`
  for expired/revoked/exhausted/unknown tokens. Dynamic playlists cannot be
  shared.
- In-app notification inbox with read state and deduplicated occurrences,
  per-account channel subscriptions, severity/event filtering, email/Telegram
  delivery status and recovery notices. Live delivery qualification remains
  external.

### Deployment and operations

- Multi-stage non-root container image, compose candidate, nginx/Caddy examples,
  `/readyz` dependency readiness, bounded Prometheus metrics, schema
  preflight/apply (`melodee-api migrate --check --require-current`), one-time
  bootstrap, extended bounded retention and backup/restore rehearsal.
- OCI version/revision labels, a reproducible locked release build and tag/version
  validation. No image, package or release has been published.

### Verification

- Complete unfiltered precheck gate (format, lints, workspace build, unit,
  doctests, contract, integration, database, ingestion, API, security, media,
  soak, dependency/licence/advisory policy, manifest, documentation,
  database-binary rule, version consistency and OpenAPI validation).
- Contract drift tests in both directions, live-response schema validation,
  database migration integrity (0000–0057, forward-only, immutable applied
  checksums) and authentication/authorization regressions.
- Synthetic 40K/150K/600K benchmarks and a separate-process resource probe are
  recorded; they are not production capacity or real-corpus qualification.

### Known limitations

- No independent security review; the browser/CSRF boundary has not been
  exercised through a real HTTPS reverse proxy.
- Real corpus, NAS/NFS, provider, live Google/SMTP/Telegram, hardware passkey,
  physical Android/MeloAmp playback and named OpenSubsonic/Jellyfin clients are
  not qualified.
- No production-like restore/PITR or upgrade/rollback drill; no multi-arch
  published image; media-tool distribution/licence decision open.
- Performance figures are synthetic; production scale/IO variance is unproven.
- S6-04 historical user-state apply and S6-05 production cutover are on HOLD.

### Outstanding qualification

The controlled external ledger remains authoritative:
[external qualification ledger](design/evidence/implementation/external-qualification-ledger.md).
Release does not imply production approval or public support.

### Versioning

`melodee-api` uses Semantic Versioning from `1.0.0`; PATCH is a compatible
correction, MINOR a compatible addition and MAJOR a breaking contract change.
`/api/v1` is preserved. Applications adopt Calendar Versioning `YYYY.M.PATCH`
determined at release time. See [ADR-0016](../design/ADR/0016-ecosystem-versioning.md)
and [release process](docs/release-process.md).

## Historical development-era revisions (pre-release; not public releases)

The entries below preserve the engineering history of the implementation. Their
contract versions (including `1.8.0`, `1.7.0`, `1.6.x` and earlier) were internal
development revisions and were never published as supported public API versions.
They were performed against the versions stated in each entry and are not
rewritten by the `1.0.0` baseline reset.

### Unreleased — 1.8.0 authentication remediation, account lifecycle and contract

- Browser sign-in (magic link, recovery, passkey, Google, bootstrap) now returns
  `HttpOnly` session cookies and no JavaScript-reachable bearer; native clients
  keep a bearer and receive no cookies. Decision recorded in ADR-0015.
- Passkey discoverable sign-in sets the session cookie; added protected-object-free
  list metadata (label/created/last-used), label editing, one-time flow-cookie
  cleanup and a real passkey recent-auth step-up that refreshes session freshness.
- Refresh accepts a browser cookie with no body, requires same-origin for cookie
  refresh, and keeps the native `accessToken` field.
- Native Google sign-in: installation-level one-time nonce, verified ID token,
  linked-identity-only exchange; unlinked identities never create accounts.
- Fresh-installation bootstrap: local `melodee-api bootstrap` command, one-time
  digest-only challenge, idempotent resume, and guards against re-initialisation.
- Administrative account lifecycle: list/detail, enable/disable (revoking sessions
  and automation credentials), capability grant/revoke, session revocation, with
  self-change and last-administrator guards.
- Security fix: automation credentials belonging to a disabled account are now
  rejected immediately.
- Public `GET /api/v1/auth/capabilities` discovery for the Auth UI.
- Canonical listener state: ratings and dislikes as separate facts, playback
  preferences, a closed 129-entry genre registry (128 ID3 baseline + Christmas
  extension) with controlled aliases, ingestion genre capture, editorial genre
  assignment and bounded seed-ordered autoplay candidates that honour dislikes and
  exclusions without hiding Tracks from search or explicit playback.
- Server-owned MQL/1: typed field registry, parser with stable positioned errors,
  bounded complexity, parameterized SQL, server-injected account scope and
  deterministic keyset pagination (`/mql/fields`, `/mql/validate`,
  `/mql/execute`).
- Static, dynamic and concert playlists: occurrence identity independent of Track
  identity (repeats are intentional), ordered entries with sections/notes,
  revisioned metadata and entry mutations, `create`/`append`/`replace` imports with
  idempotency receipts, revision-bound export snapshots, bounded unavailable-track
  marking, optional artwork through the revisioned artwork pipeline, and playlist
  occurrence preservation through canonical Track merge/split.
- Personal listening history and statistics: qualified-play history with keyset
  pagination, recently played distinct Tracks, totals, local-day buckets with IANA
  timezone support and bounded Track/Artist/Release charts, all account-scoped;
  duplicate delivery is one play and unqualified attempts are never reported.
- User-state portability: portable `melodee-user-state/1` export, digest-bound
  import preview plans with conservative conflict rules (never overwrite newer
  local ratings/unlikes/playlist edits), bounded resumable apply with plan
  revisions, idempotency receipts, reviewable unresolved legacy references,
  separate historical play summaries, and the durable `ImportState` job handler.
- S4 exit vertical proof: a canonical Track represented by two Releases keeps one
  identity and one listener state across alternate memberships, porting to a
  second account, qualifying playback/history/charts, and preferred-asset
  replacement; playlist occurrence ids survive.
- Public sharing: explicit expiring shares of one static/concert playlist, Release
  or Track with a one-time 256-bit digest-only token, immediate revocation, bounded
  metadata-open budget, scope-limited public metadata and ranged streaming, and no
  exposure of the owner's Catalog, listener state or identity; dynamic playlists
  are refused.
- Operations/deployment: multi-stage non-root container image, compose stack,
  nginx/Caddy examples, `melodee-api migrate --check --require-current` schema
  preflight, bounded Prometheus metrics, extended retention (share access 30 days,
  retired shares 90 days, import plans 365 days), and an expanded disposable
  backup/restore rehearsal covering listener state, playlists, listening history,
  protected passkey objects, artwork and shares (29 compared rows).
- Notifications: in-app inbox with read state and deduplicated occurrence counts,
  per-account channel subscriptions (in-app/email/Telegram), severity and event-kind
  filtering, email delivery through the configured relay with truthful
  `channel_unconfigured`/`no_verified_contact` status, recovery notices, and an
  audited persistent control row for every registered job kind.
- Compatibility: OpenSubsonic 1.16.1 adapter over the shared canonical services
  (library browse, search, genres, ranged streaming, cover art, favorites, ratings,
  scrobbling, playlists) with revocable per-device credentials, JSON/XML envelopes
  and an honest supported-operation matrix; `t`/`s` token auth is explicitly
  unsupported because only a credential digest is stored.
- Compatibility: music-only Jellyfin surface (server info, login, views, items,
  search, artwork redirect, ranged audio, favorites, likes, stopped-session
  playback reporting, playlists) over the shared canonical services with the same
  revocable per-device credentials and an honest unsupported list.
- Performance: added the S4/S5/S6 `listener_benchmark`, fixed Jellyfin item search
  ordering (11.2 s → 9.5 ms at 600K synthetic Tracks), added a covering
  listener-report index (history ~26 ms → ~1 ms at 600K) and recorded 40K/150K/600K
  synthetic results in `docs/benchmarks.md` and `scale-1.8.md`.
- Resource qualification: added the separate-process API probe (RSS/PSS/FD/threads/
  CPU/PostgreSQL/children) and recorded sustained mixed-workload and ingestion
  results; no failures, no child leak, connections returned to zero.
- OpenAPI 1.8.0: 62 added and 10 re-specified operations, concrete schemas,
  bidirectional route/artifact drift tests and a published contract diff.

### Unreleased — 1.7.0 administrative/auth/resource work

- Added job and Storage Asset inventories, review evidence detail, notification status and bounded Telegram delivery.
- Added session refresh (15-minute access / 90-day family) with rotation, replay detection and disabled-account checks.
- Bounded all external subprocess output and added deterministic containment fixtures.
- Reworked large-catalog search with trigram and prefix-range indexes; 600K high-frequency p95 improved from 523 ms to 71 ms in the synthetic benchmark.
- Added bounded notification/asset indexes and OpenAPI 1.7.0.

### Unreleased — concurrent quality assessment

- Fixed a duplicate-current-assessment race when the same Track was ingested concurrently; the retire+insert sequence is serialized by Track identity.
- The parallel original/reissue convergence regression passed five consecutive runs.

### Unreleased — provider evidence and completion audit

- Documented provider controls/limits and the final authorized-scope audit.
- Outcome: partially complete; independent review, real corpus/NAS/provider/client and production operations remain external.

### Unreleased — readiness and operations runbook

- Added `/readyz` reporting database and writable-storage readiness; liveness remains dependency-free.
- Added operational runbook; Telegram, container deployment, metrics and production restore remain gaps.

### Unreleased — storage failure matrix

- Added an unavailable-target move regression proving no partial target state and preservation of the verified source location.
- Documented storage failure coverage and remaining ENOSPC/NAS/retry gaps.

### Unreleased — ingestion-order convergence

- A reissue-first/original-second ingestion now converges on the same canonical Release and preserves the earliest observed original year.
- Regression covers the reversed order (the original order behavior remains covered).

### Unreleased — qualification/handoff/S4 documentation

- Added the executable Q1–Q6 Real Library Qualification Program and S4 readiness assessment.
- Updated downstream handoff to OpenAPI 1.6.2 with corrective changes, Admin UI gaps and fixture instructions.
- Reconciled root README implementation/qualification claims.

### Unreleased — backup/restore rehearsal

- Added a disposable pg_dump/pg_restore and storage-volume rehearsal; canonical/asset rows and media digest matched after restore.
- Production PITR/encryption/NAS restore remains external qualification.

### Unreleased — streaming during ingest

- The ingest benchmark can stream published Tracks while a second 40-Track Release is ingested; 2,208 ranged requests completed in 11.9 s with 19.9 ms average / 46.6 ms maximum and zero failures.
- Real-media/NAS/mixed-cover contention remains qualification work.

### Unreleased — sustained resource soak

- Added a configurable disposable ingest/normalize/report soak; 30 cycles measured RSS 9.2→9.8 MB with stable threads/FDs and bounded pool growth.
- Longer endurance, PostgreSQL/child/container resources remain qualification work.

### Unreleased — search API benchmark

- Measured the published search endpoint at 40K/150K/600K synthetic Tracks, including p50/p95/p99 and concurrent high-frequency requests.
- 600K common-term p50 was 494 ms; leading-LIKE scans remain a measured risk, not production qualification.

### Unreleased — CMA LIVE identity

- Live-classified Tracks receive the approved uppercase `(LIVE)` label before identity resolution, remaining distinct from same-title studio Tracks.
- Regression verifies distinct Track IDs and persisted titles.

### Unreleased — ingestion resilience

- Added invalid-source and Unicode path/title ingest regressions; no partial Release/assets are published.
- Documented resilience coverage and remaining ENOSPC/read-only/PostgreSQL-restart gaps.

### Unreleased — security assessment/S3-05 package

- Documented verified security controls, residual risks and the long-lived playback refresh gap.
- Added the independent S3-05 review package; self-assessment is not approval.

### Unreleased — administrative fixture matrix

- Added failed-job retry and asset-lock lifecycle API fixtures.
- Documented reusable disposable conditions covering the CLI's previously unexercised administrative operations.

### Unreleased — contract inventory/diff

- Generated the 62-operation administrative inventory and 1.6.0→1.6.2 contract diff.
- Reconciled the CLI 60-operation 1.5.4 matrix plus ingest/normalize enqueue operations to 62; no reproducible 64-operation artifact exists.

### Unreleased — core completion audit

- Recorded the final core completion audit with implemented capabilities, gate evidence, synthetic performance and exact external/authorization blockers.

### Unreleased — process CPU measurement

- Ingest benchmark records process CPU time; 40 Tracks measured 370 ms over 26.6 s, excluding ffmpeg/PostgreSQL CPU.

### Unreleased — loopback streaming measurement

- Ingest benchmark can issue concurrent ranged stream requests after ingest; 200 requests at concurrency 16 completed in 535 ms with zero failures.
- Streaming during active ingest remains unmeasured.

### Unreleased — ingest/background contention measurement

- Ingest benchmark can run continuous catalog summaries during ingest; 40 Tracks measured 90/min with reports averaging 1.4 ms and peaking at 9.1 ms.
- Streaming/cover/worker-pool contention remains unmeasured.

### Unreleased — DecentDB CLI adapter

- Added a read-only `decentdb exec` adapter with bound parameters, timeout, row parsing and entity/id/artist filtering; fake-executable fixture verifies the CLI contract.
- Real DecentDB schema/data compatibility remains qualification work.

### Unreleased — subprocess cancellation

- ffprobe/ffmpeg probe, decode and normalize calls observe the job cancellation predicate and are killed/reaped.
- Pipeline/Normalize map subprocess cancellation to the durable cancelled outcome; unit test covers forced cancellation.

### Unreleased — ingest cancellation boundary

- Added `ingest_release_with_cancel`, checked before discovery and each Track; cancellation maps to the durable cancelled job outcome.
- Database test verifies cancellation publishes no Release.

### Unreleased — bounded media subprocesses

- ffprobe/ffmpeg probe, decode and normalization subprocesses now have explicit timeouts; timed-out children are killed and reaped.
- Unit test forces a timeout and verifies prompt failure.

### Unreleased — ingest cancellation/idempotent replay

- Ingest and Normalize handlers observe durable cancellation at safe boundaries.
- API test replays the same inbound Release and verifies Release/Track/asset rows do not duplicate.
- Added normalized search-key plan timing to the synthetic performance evidence.

### Unreleased — ingest benchmark

- Added `ingest_benchmark` with disposable media/database: 40 synthetic one-second Tracks measured 92 Tracks/min, 647 ms/Track, 9.6 MB process RSS and 23.7 s for 20 WAV→MP3 conversions.
- Synthetic duration/RSS/storage limits documented; no real-media or scale qualification is claimed.

### Unreleased — provider boundary, measurements and handoff

- Added `from_decentdb_export`: a bounded read-only `melodee_provider_candidates` export adapter with deterministic Unicode/malformed-row tests.
- Recorded current 40K/600K synthetic report and 40K footprint measurements; real-media/throughput/RSS gaps are explicit.
- Published `docs/downstream-handoff.md` for CLI/Admin/Auth UI/Android/Meloamp adoption of OpenAPI 1.6.0.

### Unreleased — admin ingest/normalize enqueue

- Added capability-gated `POST /api/v1/admin/jobs/ingest` and `/normalize` with active-volume/safe-inbound-path validation and audit.
- OpenAPI 1.6.0 publishes both request/response schemas.

### Unreleased — native ingest and normalize jobs

- Added `IngestHandler`: bounded `inbound/` release discovery through the canonical pipeline, audit/progress and worker registration.
- Added `NormalizeHandler`: staged audio conversion to the accepted MP3 profile with profile verification.
- API tests demonstrate disposable inbound audio becoming a published, streamable Track, and WAV normalization.

### Unreleased — bounded reconcile job

- Added a `ReconcileHandler` for bounded inline legacy rows; it runs the no-write reconciliation service, records an audit summary and is registered in the worker loop.
- API test verifies the job succeeds without changing Catalog rows.
- C6 contract test now validates a live correction export followed by a dry-run import report.
- Ingest, Normalize and ImportState handlers remain.

### Unreleased — C6 job event stream contract

- OpenAPI 1.5.4 documents the bounded `text/event-stream` job-progress response and `once=true` verification query.

### Unreleased — C6 report CSV contract

- OpenAPI 1.5.3 documents `format=json|csv` and `text/csv` responses for every report read.

### Unreleased — C6 legacy import contract

- OpenAPI 1.5.2 adds bounded legacy export/preview/reconcile/inventory schemas and validates the live reconcile report.

### Unreleased — C6 correction export contract

- OpenAPI 1.5.1 adds bounded correction-export/import schemas and validates the live export document.
- Interactive logout and C6 review/MQS/storage/reporting schemas remain included.

### Unreleased — interactive logout

- Added `POST /api/v1/auth/logout` for interactive sessions: revokes the session family, records `auth.logout`, and clears the HttpOnly session/CSRF cookies.
- API test verifies cookie and bearer invalidation; Auth UI sign-out added.
- Added C6 review, lock, merge/split, match-decision and MQS assessment/reassessment schemas with serialized-response validation.

### Unreleased — API security headers

- Health/API responses now include `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY` and a restrictive CSP.
- Contract test asserts the headers; browser/S3-05 security qualification remains.

### Unreleased — C6 scopes, absolute device URI and Auth UI

- Automation/device scopes now include `reporting.read`, `operations.read/write`, `catalog.admin.read/write`; admin routes require both the credential scope and the account capability.
- Device start returns an absolute `{MELODEE_PUBLIC_BASE_URL}/auth/device` URI; a new authenticated approval-details endpoint exposes account/client/scopes/expiry before consent.
- Completed OpenAPI request/response schemas for C6 report, job, schedule, progress, snapshot and storage controls; added serialized-response and scope-escalation/revocation tests.
- Added an initial sibling Auth UI (Vite/React/Mantine) with magic-link sign-in, device-code consent and approve/deny; HttpOnly session cookie + CSRF + same-origin enforcement, CSP/security headers, 3 UI tests and build pass.
- Acknowledged CLI C4 commit `50f36c4`. Browser/device qualification, CSP review and S3-05 review remain.

### Unreleased — device login audit (S3-03, in progress)

- Successful device-authorization token issuance records `auth.login` with `method=device`; API test asserts one event.
- Auth UI, CLI C4 storage/revocation UX and independent security review remain.

### Unreleased — integrity probe job (S2-05, in progress)

- Added `ProbeHandler` for `action: verify` jobs: streams the stored asset through SHA-256, checks digest/byte size, audits success, and quarantines on mismatch with a permanent failure.
- API test verifies healthy bytes and then corrupts the file to confirm quarantine. Large-file/scheduled probe qualification remains.

### Unreleased — queued quarantine/release jobs (S2-02, in progress)

- The storage lifecycle handler now accepts queued `quarantine`/`release-quarantine` actions in addition to moves.
- API test verifies both transitions through the durable worker; direct admin endpoints remain.
- Real NAS/NFS/recurring operational qualification remains.

### Unreleased — provider circuit metrics in reports (S2-06, in progress)

- Provider JSON/CSV reports now include `circuits` and `openCircuits`.
- API assertion covers the empty state; real-provider health interpretation remains qualification work.

### Unreleased — scheduled move rehearsal (S2-05, in progress)

- Added an API test that schedules a `publish` move payload, materializes the due occurrence and executes the durable `MoveHandler`; the asset reaches the second volume.
- Recurring/NAS/NFS operational qualification remains.

### Unreleased — asset quarantine/release (S2-02, in progress)

- Added `0040_asset_quarantine`, `POST /admin/storage/assets/{id}/quarantine` and `.../release-quarantine` (admin_storage, audited).
- Quarantined assets retain bytes/locations but are excluded from playback; release restores streaming. API test covers both transitions.
- OpenAPI 1.3.0 (98 paths/110 operations, digest `a147de41e538…`), CLI pin handoff updated.

### Unreleased — scheduled job payloads (S2-05, in progress)

- Added bounded `job_schedule.payload_json`; due occurrences copy it into `job_argument`.
- Schedule creation accepts optional `payload`; schedule DTOs expose `hasPayload`.
- Database test verifies the payload reaches the enqueued job. Scheduled-move operator/qualification coverage remains.

### Unreleased — provider circuit administration (S2-03/S2-05, in progress)

- Added `GET /admin/providers/circuits` and `DELETE /admin/providers/circuits/{host}` (admin_catalog) to inspect/reset provider circuits, with audit.
- OpenAPI additively advances to **1.2.0**, 96 paths/108 operations, digest `39d79865b477…`; CLI pin handoff updated.
- Real provider terms/corpus remain.

### Unreleased — OpenAPI gate hardening

- The `openapi` precheck now verifies every schema-ref target resolves, every `{path}` parameter is documented and every operation has a success response.
- Existing served-artifact, live-response schema and route-mounted tests remain.

### Unreleased — contract route coverage regression

- Added a contract test that fills every published OpenAPI path parameter, dispatches every documented method through the router and rejects 404/405 (route/operation drift).
- Lazy-pool acquisition is bounded so the route sweep remains fast without a database.
- This complements the existing served-artifact equality, required-path and live-response JSON-Schema tests.

### Unreleased — persistent provider circuit (S2-03/S2-05, in progress)

- Added `provider_circuit` metadata: five consecutive failures open a provider host for five minutes; open circuits are refused before any network attempt, and success resets the state.
- Database test covers open, cooldown and reset. Retry/DNS hardening and real-provider qualification remain.

### Unreleased — provider DNS/private-address hardening (S2-03/S2-05, in progress)

- Provider artwork resolution now rejects private, loopback (except explicit test hosts), link-local, unspecified and multicast addresses, and pins the resolved address for the request to limit DNS rebinding.
- Added address-policy unit coverage. Persistent circuit state and real-provider qualification remain.

### Unreleased — bounded provider artwork retry (S2-03/S2-05, in progress)

- Provider artwork fetch now retries 429/5xx/transport failures at most twice with Retry-After-aware, capped backoff.
- Unit test serves 503 then 200 and verifies exactly two attempts.
- Persistent circuit state, real provider terms and DNS-rebinding hardening remain.

### Unreleased — loopback HTTP cover rehearsal (S2-05, in progress)

- Extended `cover_benchmark` with `MELODEE_BENCH_HTTP=1`: 300 variant requests at concurrency 16 over an in-process loopback server.
- Reference-host result: 56.1 ms cold / 43.8 ms warm, zero failures; direct storage ~0.30 ms/variant.
- Still excludes a reverse proxy, real network, unrelated concurrent traffic and real provider artwork.

### Unreleased — automation self-revocation (S3-03, in progress)

- Added `DELETE /auth/automation-tokens/self`: an automation credential can revoke only itself; interactive sessions are refused.
- API test verifies self-revocation and immediate 401 on reuse. The route is intentionally outside the scope allowlist but cannot affect another token.
- Contract 1.1.0 adds this operation; digest updated. Device/CLI storage UX and independent security review remain.

### Unreleased — queued storage move (S2-02, in progress)

- Added bounded `0037_job_argument` payloads, `POST /admin/storage/assets/{asset_id}/move-jobs`, and a durable `MoveHandler` registered for `Publish` jobs.
- The handler opens both mounted volumes by recorded markers and executes the verified copy→switch→reclaim move with worker audit. API test verifies the asset moves to the second volume.
- OpenAPI advances additively to **1.1.0** (new operation; digest `cf1563082facc…`). NAS/NFS/stale-handle and quarantine qualification remain.

### Unreleased — synthetic report write-contention measurement (S2-06, in progress)

- Added `MELODEE_BENCH_CONTENTION` to the guarded report benchmark: concurrent event-insert workers during report queries.
- Reference-host 40K result: catalog 17 ms, ingestion rollup 278 ms, contention wait 1.06 s.
- This measures PostgreSQL write/IO contention only; report-data dependence, playback/ingestion/cover mixed workloads, large exports and CLI/Admin parity remain.

### Unreleased — S1-06 contract correction and acceptance review

- OpenAPI 1.0.1: `Membership.track` now references `TrackRef {id,title}`; public identifier schemas carry UUID formats; protected operations document 401/403. Provenance/digest updated (`9dfd…`); URL major remains `/api/v1`.
- Added live-response JSON-Schema validation for nested TrackRef, required/nullable fields, pagination cursors, error envelopes and public UUID-only identifiers.
- Added full 15-owned + 3-exclusive Virtual Release server evidence (18 canonical memberships, no copies) and an explicit capability-gated preferred-media switch requiring an available asset with a verified location and recording audit; automatic upgrades remain disabled.
- Reviewed the CLI C3/flagship proof; S1-06 is VERIFIED at packet scope. Real-corpus/NAS/device, client playback and production auth remain open; the CLI must re-pin 1.0.1/`9dfd…` itself.

### Unreleased — bounded soak regression (gate completeness)

- Added `tests/soak.rs`: 200 session cycles, 200 job cycles and 50 report queries against a disposable database, no sleeps, 60 s ceiling.
- Configured `suite:soak` in the gate and CI database job. The full gate now executes all 30 checks with no skips.
- This is churn regression only; 24-hour endurance/resource-leak qualification remains S6.

### Unreleased — security regression suite (S0-06/S3)

- Added configured `tests/security.rs` covering missing/malformed bearer rejection with correlation ids, admin capability denial, automation-scope escalation denial, public openapi/health access and bounded invalid cursors.
- The full gate now executes `suite:security`; `suite:soak` remains the only planned gate gap.
- This is regression coverage, not the independent security review required by S3-05.

### Unreleased — device attempt budget (S3-03, in progress)

- Added `0036_device_attempt_budget`: 10 approval/denial attempts per account per 15 minutes, returning `429 too_many_device_attempts`; stale attempts clean up after one day.
- API test exhausts the budget. Auth UI/real CLI integration/security review remain.

### Unreleased — synthetic 100-cover derivative rehearsal (S2-05, in progress)

- Added guarded `cover_benchmark`: 100 generated covers, 300 JPEG derivatives.
- Reference-host direct storage/service result: seed 80.0 s, cold 300 variant resolutions 90.4 ms total (0.30 ms avg), warm 88.8 ms (0.30 ms avg), 468 KiB.
- Not HTTP/reverse-proxy, concurrent grid, real-provider or real-cover qualification.

### Unreleased — synthetic 600K report rehearsal (S2-06, in progress)

- Parameterized the guarded report benchmark with `MELODEE_BENCH_TRACKS` (up to 600,000) and spread seeded rows across the 24-hour reporting window.
- 600K reference-host result: catalog 105 ms, two-day ingestion rollup from 600K effects 2,765 ms, jobs 3 ms, storage 1 ms, seeding 44 s.
- Still synthetic: no contention, privacy small-cohort, large-export or CLI/Admin qualification.

### Unreleased — complete OpenAPI route coverage (S1-06, in progress)

- Expanded `openapi/v1/openapi.json` from the native-client subset to every implemented versioned route: 91 paths/103 operations, including admin operations and all auth/passkey/Google/device flows.
- The gate OpenAPI check and served-vs-checked-in contract test still pass.
- Generic success/error responses are documented for admin/auth operations; request/response schemas for those surfaces can be refined additively.

### Unreleased — synthetic 40K report rehearsal (S2-06, in progress)

- Added guarded `report_benchmark` binary seeding 40K Tracks/events/ingestion effects and timing catalog/ingestion/job/storage reports.
- Reference-host synthetic result: catalog 9 ms, two-day ingestion rollup from 40K effects 206 ms, jobs 2 ms, storage 2 ms; seeding 2.6 s.
- Documented synthetic/warm-cache/no-contention limits; 600K, privacy small-cohort review, MQL and CLI/Admin parity remain.

### Unreleased — optional WebAuthn AAGUID allowlist (S3-01, in progress)

- Added `MELODEE_WEBAUTHN_ALLOWED_AAGUIDS` (comma-separated 32-hex, normalized).
- When configured, registration rejects authenticators outside the allowlist before storing a credential, returning `422 passkey_attestation_not_allowed`.
- Added config validation and an API rejection test. This is an operator policy, not FIDO MDS/attestation-chain validation.

### Unreleased — report cost instrumentation (S2-06, in progress)

- Catalog, storage, quality, provider and job reports now emit `Server-Timing: report;desc=<domain>;dur=<ms>` for JSON and CSV responses.
- API test asserts the timing header. This is observability instrumentation, not yet a representative 40K/600K performance qualification; measured cost and CLI/Admin surfaces remain.

### Unreleased — read-only legacy reconciliation (S2-01, in progress)

- Added `POST /admin/legacy/reconcile`: validates a bounded legacy export and reports canonical Track candidates by normalized title plus optional duration tolerance.
- Outcomes are matched/ambiguous/unmatched with explicit `writes:false`; nothing is auto-accepted.
- API test verifies candidate ids and an unchanged Track count. Actual protected-export import/rehearsal remains.

### Unreleased — device denial and cleanup (S3-03, in progress)

- Added `POST /auth/device/deny` for recent-session denial; polling a denied code returns `access_denied`.
- Cleanup removes device codes after a 30-day post-expiry retention.
- API test covers denial; database cleanup test covers expired code removal.
- Auth UI, real CLI integration and security review remain.

### Unreleased — headless CLI device authorization (S3-03, in progress)

- Added `0035_device_authorization` and API-side device grant endpoints (`/auth/device/code`, `/auth/device/approve`, `/auth/device/token`).
- Device/user codes are digest-only; approval requires a recent interactive session; polling respects the advertised interval; an approved grant yields exactly one normal scoped automation credential.
- Added API coverage for pending, approval, token issuance/use, replay rejection and invalid client id.
- Auth UI/verification page, real CLI C4 integration, device matrix and security review remain.

### Unreleased — artwork derivative cache budget (S2-05, in progress)

- Added `POST /admin/artworks/prune-cache` with distinct-byte accounting.
- Evicts variants of retired artwork revisions oldest-first until `maxBytes`; current revisions and source rows are never evicted, and files are removed only when no remaining reference exists.
- API test verifies retired derivatives are gone while the current revision still serves.
- Broader storage quota/private-cache policy remains.

### Unreleased — opt-in provider artwork acquisition (S2-05, in progress)

- Added `MELODEE_ARTWORK_PROVIDER_HOSTS` and `POST /admin/artworks/{kind}/{id}/fetch`.
- Fetches only explicitly allowlisted hosts, requires HTTPS except loopback tests, disables redirects, bounds bodies to 10 MiB and accepts JPEG/PNG only; downloaded bytes still use the normal artwork validation/derivative pipeline.
- Added a local-server API test for successful import and non-allowlisted rejection. Real provider terms/coverage and private cache/quota remain.

### Unreleased — discoverable passkey sign-in (S3-01, in progress)

- Added `0034_passkey_sign_in_ceremony` and public `GET /auth/passkeys/sign-in/start` / `POST /auth/passkeys/sign-in/finish`.
- The sign-in ceremony is bound to an HttpOnly cookie; the assertion resolves the credential globally, verifies signature/user handle/counter, advances state and issues a durable session plus an `auth.login` event.
- Extended the synthetic Ed25519 API test through full passkey sign-in.
- Attestation policy, auth UI and security review remain.

### Unreleased — WebAuthn registration/assertion completion (S3-01, in progress)

- Added `POST /auth/passkeys/register/finish` and `POST /auth/passkeys/authenticate/finish` using passkey-auth: full challenge/origin/RP/UV/signature/counter verification.
- Registration stores COSE public keys as protected files and persists credential id/counter/transports/AAGUID/backup state; assertions persist the advanced counter/backup state before responding.
- Added a synthetic Ed25519 end-to-end API test covering registration, assertion, counter persistence and listing.
- Remaining: unauthenticated passkey sign-in, attestation/MDS policy, auth UI and security review.

### Unreleased — S1-06 authorization, OpenAPI contract, CLI test credential

- S1-06 is no longer on authorization HOLD: the owner authorized `melodee-cli` integration, and its C0/C1/C2A/C2B are independently verified. The full vertical proof remains in progress.
- Published the authoritative OpenAPI 3.1 artifact at `openapi/v1/openapi.json`, served unauthenticated at `GET /api/v1/openapi.json` with a contract version/ETag. Gate and contract tests validate versioning, operationIds, required paths and served-vs-checked-in equality.
- Documented URL-major/contract-version rules and client negotiation in `docs/api-versioning.md`.
- Added an explicitly guarded, disposable scoped CLI test credential (`MELODEE_ALLOW_TEST_CREDENTIALS=1`) for initial C3 integration; normal bearer/scope enforcement applies and full native CLI auth remains S3-03/C4.

### Unreleased — WebAuthn ceremony start phase (S3-01, in progress)

- Added passkey-auth 0.3.2 (MIT/Apache) and relying-party configuration (`MELODEE_WEBAUTHN_RP_ID/RP_NAME/ORIGIN`), requiring user verification and user handles.
- Added `0033_passkey_ceremony` durable short-lived state and register/authenticate start endpoints returning browser-ready challenges.
- API test covers challenge shape, persisted ceremony state and the no-passkey conflict. Finish/verification endpoints and credential field persistence remain.

### Unreleased — login audit events and Google flow cleanup (S3-01, in progress)

- Successful magic-link, recovery and Google sign-in flows record compact `auth.login` events with a method reason.
- Cleanup removes expired Google browser-flow rows in addition to expired nonces.
- API tests assert login events for magic-link and recovery.

### Unreleased — Google sign-in for linked identities (S3-01, in progress)

- Added `0032_google_sign_in_flow` (nullable account, explicit `link`/`sign_in` purpose).
- Added public `GET /auth/google/sign-in/start` and callback: state/nonce/PKCE flow, code exchange, token/nonce verification, linked-subject lookup and durable session issuance.
- Unlinked Google subjects are refused; no account creation or email joining. Controlled flow test covers linking followed by sign-in.

### Unreleased — Google browser authorization-code flow (S3-01, in progress)

- Added `0031_google_flow` with account-bound state/nonce digests and expiry.
- Added `GET /auth/google/start` (recent session) generating state, nonce and PKCE S256, holding the verifier only in an HttpOnly/SameSite cookie, and `GET /auth/google/callback` (public) consuming state once, exchanging the code, verifying the ID token/nonce and linking.
- Controlled JWKS/token test exercises exchange/verification and replay rejection. Unauthenticated sign-in/account creation, real Google/cookie deployment testing, auth UI and security review remain.

### Unreleased — CSV parity for operational reports (S2-06, in progress)

- Catalog, storage, quality, jobs and provider reports accept `?format=csv` in addition to JSON.
- Nested maps flatten to `metric,key,value` rows with formula-prefix/quoting protection; scalar metrics use an empty key.
- Catalog CSV API test asserts content type and flat rows.

### Unreleased — passkey management and Google nonce cleanup (S3-01, in progress)

- Added session-only `GET /api/v1/auth/passkeys` and recent-auth `DELETE /{id}`; revoking the last usable path (contacts + identities + passkeys) returns 409.
- Usable-path counting now includes active passkeys.
- Cleanup removes expired Google nonces after a 24-hour post-expiry retention.
- Tests cover passkey path counting and nonce cleanup. WebAuthn enrollment/assertion validation and browser OAuth remain.

### Unreleased — Google ID-token linking (S3-01, in progress)

- Added Google configuration (`MELODEE_GOOGLE_CLIENT_ID` with issuer/JWKS defaults).
- Added `0030_google_nonce` and account-bound one-time nonce creation/consumption.
- Added RS256/JWKS/issuer/audience/expiry/nonce verification and authenticated `POST /auth/google/nonce` + `/link`; no email-based joining or account creation.
- Tests cover a locally served JWKS/test token and nonce one-time/expiry/account binding. Browser OAuth flow, unauthenticated sign-in and real Google testing remain.

### Unreleased — measured source lineage for AQS (S2-04, in progress)

- Added `0029_asset_lineage`: nullable bitrate/source-lineage facts on `media_asset`, with unknown kept null.
- Ingestion derives lineage from inspected source codec and uses it for AQS/combined; reassessment reads stored lineage instead of reverting to unknown.
- Quality API test asserts available AQS/combined and no unknown-lineage flag for a verified WAV source. Transcode/known-lossy detection and real calibration remain.

### Unreleased — legacy export preview (S2-01, in progress)

- Added a bounded no-write preview for a JSON legacy Track export: required-field validation, accepted/rejected rows with stable reasons, provider-id mapping, deferred/unknown-field reporting and explicit `writes:false`.
- Added `POST /api/v1/admin/legacy/preview` (`admin_catalog`, 8 MiB body, 50,000 rows); unit/API tests cover the contract, invalid schema and non-mutation.
- Actual protected-export reconciliation/rehearsal remains open.

### Unreleased — ordered alias scopes in ingestion (S2-01, in progress)

- Artist resolution now accepts ordered alias scopes; the first scope with one alias wins, ambiguity stops fallback, and empty scopes fall through to exact-name resolution.
- Ingestion consults `ingestion` then the input `sourceNamespace`, enabling source-specific curated aliases without hard-coding one scope.
- DB test covers ordered precedence, isolation and ambiguity.

### Unreleased — merge-journal import policy (S2-01, in progress)

- Correction export now includes Track merge-journal entries (source/target ids, actor, reason, merged time, reversal state).
- Import validates merge entries but never replays them; they are reported under `merges.skipped` for operator review, so importing an untrusted document cannot retire identities. API test verifies the live Track count is unchanged.

### Unreleased — legacy C# Track field inventory (S2-01, in progress)

- Added a versioned field-by-field mapping for the architecture 09 §7.1 C# Track inventory: native ownership, direct/derived/deferred/import-only/external-id disposition and constraints.
- Exposed `GET /api/v1/admin/legacy/track-fields` for migration tooling; unit/API tests assert completeness and non-blank ownership.
- This is a mapping contract, not an actual legacy data import/reconciliation rehearsal.

### Unreleased — reference calibration harness (S2-04, in progress)

- Added `src/calibration.rs`: deterministic synthetic reference cases for metadata scores/contradictions, unknown-lineage null AQS and a would-be upgrade remaining review.
- Added `GET /api/v1/admin/quality/calibration` with an explicit `synthetic_reference` evidence scope, failure list and automatic-upgrade counters; API/unit tests assert zero failures/auto-upgrades.
- Real labelled calibration corpus, final weights and margins remain open.

### Unreleased — passkey protected objects and registry (S3-01, in progress)

- Added `0028_auth_passkey`: protected public-key objects referenced by digest/volume/path/size and a passkey credential registry (opaque id, object, sign count, transports, AAGUID, backup state, revocation).
- Added `src/auth/passkey.rs`: publish/register/list/read/revoke with duplicate/foreign-object guards; public-key bytes stay in storage.
- DB test covers store/register/list/read/revoke and reference-only storage. WebAuthn assertion validation/API remain.

### Unreleased — explicit report timezones (S2-06, in progress)

- Added `0027_report_timezone`: rollups are keyed by metric/bucket/scope/timezone.
- Ingestion report recompute/read accepts a validated IANA timezone (default UTC), groups with `AT TIME ZONE`, and generates local-day buckets; DST is handled by PostgreSQL.
- Added `timezone` query support and invalid-zone rejection; tests compare UTC/local totals.

### Unreleased — immutable report snapshots (S2-06, in progress)

- Added `0026_report_snapshot`: bounded JSONB report documents with kind/generation/dictionary version and public ids.
- Added capture/list/read endpoints for catalog/storage/quality/jobs/provider snapshots and 730-day snapshot retention in the Cleanup handler.
- API test captures/lists/reads a catalog snapshot; cleanup test verifies old snapshot removal.

### Unreleased — scheduled report rollup job (S2-06, in progress)

- Added the `report` job kind to job/control/schedule constraints with a seeded control row.
- Added `ReportHandler` recomputing 1–90 days of ingestion rollups from the durable job batch size; registered it in the binary worker loop after Reassess/Cleanup.
- Database test runs a Report job through the kind-filtered runner and verifies materialized coverage rows.

### Unreleased — optional AIR decision boundary (S2-04, in progress)

- Added `0024_air_decision` and `src/air.rs`: strict candidate-bound request/response schema, hard timeout, accept/reject/abstain, and advisory persistence with model/evidence references.
- Wrong candidate ids, extra fields, out-of-range confidence and timeouts are rejected; a reject decision records evidence without creating or deleting identity.
- AIR remains disabled in ingestion; calibration, approved model scopes and privacy review remain open.

### Unreleased — SMTP authentication mail delivery (S3-01, in progress)

- Added optional SMTP configuration (host/port, username/password redacted, from, STARTTLS/implicit TLS/loopback-only plaintext, public base URL).
- Added lettre/rustls delivery wired into startup, using the existing magic-link/contact/recovery endpoints. One-time tokens are not logged.
- Tests cover config validation/redaction, purpose-specific links, remote-plaintext refusal and delivery to a controlled local SMTP relay.
- Dependency licences recorded (lettre MIT, CDLA-Permissive-2.0 webpki-roots, 0BSD quoted_printable); build scripts disable ccache in `.cargo/config.toml`.

### Unreleased — report rollup retention (S2-06, in progress)

- Added bounded rollup deletion (30–3650 days; Cleanup uses 730).
- The Cleanup handler now combines auth metadata, provider-cache purge and rollup retention into one job and reports a single removed count.
- Cleanup test inserts a year-2000 rollup and verifies removal.

### Unreleased — cleanup job handler (S2-05, in progress)

- Added `CleanupHandler` removing expired authentication sessions, links and request-budget windows through the durable job runner.
- The binary worker loop now tries Reassess first and Cleanup second; it sleeps only when neither kind is due.
- Database test enqueues a Cleanup job and verifies expired auth metadata is removed.

### Unreleased — binary worker loop (S2-05, in progress)

- Added kind-filtered job claiming (`claim_next_kind`) and `run_once_kind` so specialized handlers cannot consume jobs they do not implement.
- The binary now starts a worker loop when the native API is configured, claiming only `Reassess` jobs with `ReassessHandler`, using a 30-second lease with idle/error backoff and shutdown abort.
- Database test proves a queued Cleanup job is left untouched while Reassess runs.

### Unreleased — reassess job handler (S2-04, in progress)

- Added `ReassessHandler`, a library job handler that runs the bounded stale-assessment sweep using the job's per-type batch size, reports progress and returns transient failures for retry.
- Reporting test enqueues a `Reassess` job, runs it through `jobs_runtime::run_once`, and verifies a third assessment revision. The binary worker loop remains unstarted.

### Unreleased — bounded quality reassessment (S2-04/V24, in progress)

- Added stale-policy/age detection and bounded reassessment from stored Track, credits, membership, artwork and preferred-asset facts; each reassessment appends a revision and retires the previous current row.
- Added `POST /api/v1/admin/quality/reassess?limit=` with audit counts. Unknown lineage keeps AQS/combined null.
- Reporting test marks policy drift, runs the sweep and verifies a fresh revision.

### Unreleased — MQS/AQS assessment persistence (S2-04/V24, in progress)

- Added `0023_quality_assessment`: one current assessment per Track plus revision history with policy/registry versions, nullable metadata/audio/combined scores, freshness, eligibility, compact evidence mask and normalized concern flags.
- Added `src/store/quality.rs`: transactional replace/append and current read model.
- Ingestion records the reference MQS-M/AQS assessment for committed Tracks; unknown source lineage leaves AQS/combined `NULL` with a `source_lineage_unknown` flag rather than zero.
- Added `GET /api/v1/admin/tracks/{id}/quality`; quality report coverage is computed as current/partial/missing.
- AIR, calibration, bounded reassessment, C# inventory reconciliation and automatic upgrades remain open.

### Unreleased — quality/admission report (S2-06, in progress)

- Added `GET /api/v1/admin/reports/quality`: review cases by state/reason, open count and oldest age, last-24h attempt outcomes, committed effect outcomes and generation instant.
- The report explicitly returns `assessmentCoverage: missing`; MQS/AQS assessment persistence remains V24, so review cases are not presented as scores.
- Reporting test records an open review and asserts the quality summary.

### Unreleased — versioned correction export/import (S2-01, in progress)

- Added schema-versioned correction JSON for curated aliases, scoped match decisions, active field locks and Track asset locks; merge journals are deliberately excluded.
- Added capability-gated export and dry-run/idempotent import: bounds/schema validation, equal-value skips, conflicting values reported without overwrite, and importer-identity audit rows.
- API test covers export, dry-run, replay idempotency, new alias/decision creation, conflicting lock preservation and unsupported-schema rejection.

### Unreleased — artwork cache pruning (S2-05, in progress)

- Artwork imports serialize per owner with a transaction advisory lock before retiring/replacing the current revision.
- Added `POST /api/v1/admin/artworks/prune`: retain the last N (0–100, default 2) revisions, remove older derivative rows and delete files only when no remaining variant references the path. Authoritative artwork rows remain; audit records counts.
- Test creates two distinct images, verifies 100/250/500 variants across revisions, prunes revision 1, and confirms the old URL is 404 while the current revision still serves with shared-path safety.

### Unreleased — provider and operations reports (S2-06, in progress)

- Added live provider summary (snapshots by status/provider, cache/negative/expired entries, retained budget windows) and operations summary (jobs by state/kind, last-24h attempt outcomes, oldest queued age, retrying/failed/cancel-request counts).
- Added capability-gated `GET /api/v1/admin/reports/providers` and `/jobs`; the reporting API test asserts a completed Probe job and zero-cache provider coverage.
- Quality/AIR report scopes, retained rollups, timezone policy, CLI/Admin surfaces and measured report cost remain.

### Unreleased — external identity linking (S3-01, in progress)

- Added `0022_auth_external_identity`: account-owned provider/issuer/subject rows with one active subject per issuer and link/verification/unlink instants.
- Added `src/auth/linking.rs`: idempotent linking for already-validated assertions, subject conflict detection, compact events, usable-path counting and serialized unlink that refuses to remove the last verified contact/external identity.
- Added session-only `GET /api/v1/auth/identities` and recent-auth `DELETE /{id}`; cross-account ids return 404 and last-path removal 409.
- Tests cover idempotence, unique subject/conflict, last-path guard, contact-provided path and API behavior. Google/WebAuthn assertion validation and provider callbacks remain.

### Unreleased — ordinary email recovery (S3-01, in progress)

- Added `0021_auth_recovery` with a purpose-separated one-time recovery link.
- Added public `POST /api/v1/auth/recovery` and `/confirm`: non-enumerating requests, fixed-window recovery budget, optional binding, atomic consumption, revocation of every existing session family, an `auth.recovery` event and a fresh durable session.
- API test covers delivery, existing-device revocation, fresh-session use, replay 401, unknown-address non-enumeration and one audit event.

### Unreleased — scoped aliases in ingestion resolution (S2-01, in progress)

- Added `resolve_or_create_artist_scoped`: precedence is accepted external identity, unique curated alias for the requested scope, exact normalized-name candidates, then creation. Two aliases in one scope are ambiguous and create nothing.
- Ingestion now resolves main Artists and credits with scope `ingestion`; unchanged unscoped calls retain their previous behavior. A string match outside the scope cannot join an Artist.
- Database test covers scoped reuse, no global fallback, other-scope isolation and two-alias ambiguity.

### Unreleased — artwork variants (S2-05, in progress)

- Added `0020_artwork`: revisioned artwork selections with one current row per owner and precomputed derivative metadata (digest, dimensions, volume-relative path, byte size) only.
- Added `src/artwork.rs`: bounded ffprobe validation, 100/250/500 square JPEG derivatives (recipe v1), deterministic auxiliary publication, revision replacement and immutable variant lookup.
- Added capability-gated 10 MiB artwork upload and public immutable delivery with strong digest ETag, one-year immutable cache, conditional 304 and 404 for unknown revision/size.
- API test exercises a real non-square PNG, square crops, all sizes, ETag/304, revision replacement, invalid input and storage metadata. Provider artwork, cache eviction and cover-grid burst qualification remain.

### Unreleased — session/device management and auth events (S3-01, in progress)

- Added `0019_auth_events`: compact metadata-only authentication security events.
- Added account session/device management: list active sessions with a current flag, revoke one session family by public id, and revoke every other device while keeping the caller. Another account's session id is indistinguishable from unknown. Revocation advances family state so all tokens in it fail immediately.
- Added conservative set-based cleanup for expired sessions/families/links/budget windows with a 24-hour post-expiry retention; live sessions are untouched.
- Tests cover listing/current flag, remote revocation, caller preservation, other-device logout, audit rows, cross-account 404 and cleanup.

### Unreleased — recent-authentication step-up (S3-01, in progress)

- Added a step-up freshness check for sensitive account actions: the request identity records the interactive session issue instant; actions such as minting automation credentials or enrolling a contact require a session issued within the five-minute reference window and return `403 reauthentication_required` otherwise. Automation credentials never satisfy step-up.
- API test ages a session, verifies both denials, and proves a fresh sign-in restores the action.

### Unreleased — contact enrollment and verification (S3-01, in progress)

- Added `0018_auth_contact_verification`: one-time link purposes are now `sign_in` and `verify_contact`.
- Added session-only `POST/GET /api/v1/auth/contacts` and public `POST /api/v1/auth/contacts/verify`: normalized contact enrollment, purpose-separated one-time verification, atomic verified state, another-account conflict and replay rejection.
- Contact verification and sign-in share digest-only links/budgets but cannot be substituted for each other. Tests cover enroll→verify→sign-in, replay and ownership conflict. SMTP delivery, recovery/linking, OIDC/passkeys and security review remain.

### Unreleased — one-time magic-link sign-in (S3-01, in progress)

- Added `0017_auth_magic_link`: account-owned verified email contacts, digest-only one-time magic links with optional binding, expiry/consumption, and shared fixed-window request budgets.
- Added `src/auth/magic_link.rs` and public `POST /api/v1/auth/magic-links` / `/confirm`: non-enumerating accepted responses, injected asynchronous delivery (no token logging), atomic one-time consumption and durable session issuance on confirmation.
- Tests cover binding mismatch, replay, expiry, fixed-window budgets, unknown-address non-enumeration, normalized lookup, captured delivery and session use. Public contact verification, SMTP delivery, recovery/linking, OIDC/passkeys and security review remain.

### Unreleased — scoped automation credentials (S3-01/S3-03, in progress)

- Added `0016_auth_automation`: digest-only scoped credentials with owner/name/purpose/expiry/revocation/last-use and a controlled scope vocabulary (`catalog.read`, `catalog.favorite.write`, `playback.report`).
- Added `src/auth/automation.rs` and session-only `/api/v1/auth/automation-tokens` issue/list/revoke endpoints; raw tokens are returned once.
- API middleware now distinguishes sessions from automation credentials and enforces a route/method scope allowlist; administration, credential minting and unknown routes are denied to automation tokens. Capability checks also require the matching scope.
- Tests cover digest-only storage, read access, missing-scope denial, admin/mint denial, favorite/play operations with granted scopes, listing, revocation and unknown-scope rejection. Enrollment, recovery/linking, OIDC/passkeys and security review remain.

### Unreleased — durable authentication sessions (S3-01, in progress)

- Added `0015_auth_sessions`: persistent session families and sessions storing only SHA-256 token digests, with generation, active/rotated/revoked state, rotation/absolute expiry, replay-detection instant and scalar-only constraints.
- Added `src/auth/durable.rs`: issue/authenticate/rotate/revoke with row locking, one-winner rotation, replay-triggered family revocation, distinct expired/rotation-expired failures and public-id reconstruction via `TokenDigest::from_hex`.
- Migrated the secured native API middleware to the durable store; every authenticated API test now proves persistence rather than an in-memory session.
- Database test covers digest-only storage, rotation generation, old-token replay/revocation, explicit revoke and expiry. Enrollment, magic links, Google/passkeys, recovery/linking, scoped automation tokens and security review remain S3 work.

### Unreleased — administrative storage controls (S2-02, in progress)

- Added capability-gated (`admin_storage`) storage API: list volumes with identity/status/owner epoch/placement; update status, priority and free-space reserve with `expectedOwnerEpoch` fencing; move an asset between mounted volumes using the copy→verify→switch→reclaim service with target reserve/epoch checks and audit.
- Volume control success increments the owner epoch, fencing in-flight publishers; stale epochs return 409. The move endpoint validates both mounted handles and never falls back to an arbitrary path.
- API test covers 403, epoch conflicts, a real cross-volume move to a second mounted volume, old-generation reclamation and location generations. NAS/container qualification and scheduled/quarantined moves remain open.

### Unreleased — catalog and operational reporting (S2-06, in progress)

- Added `0014_reporting_rollups`: one scalar report row per metric/UTC day/scope with value, sample count, dictionary version, coverage, computed instant and source watermark.
- Added `src/store/reports.rs`: idempotent bounded ingestion rollup recomputation from durable effects/attempts/reviews (delete-and-replace, zero-filled scanned days, late corrections reflected), live catalog and storage summaries with unknowns/coverage, and formula-safe CSV.
- Added capability-gated (`admin_reports`) report API: catalog, storage and ingestion JSON/CSV with default 30-day and maximum 366-day ranges and inverted-range rejection.
- Tests cover capability isolation, real-effect counts, repeated reads (no duplicate rollups), a late correction, CSV safety and range validation. S2-06 remains IN_PROGRESS for quality/AIR/provider scopes, scheduled/retained rollups, timezone policy, CLI/Admin UI and measured performance.

### Unreleased — worker runtime and progress stream (S2-05, in progress)

- Added `src/jobs_runtime.rs`: generic job handler execution with claim-epoch fencing, lease heartbeat, current per-type timeout/batch policy, a dedicated timeout deadline, cancellation observation at each heartbeat, and recorded `succeeded`/transient-retry/permanent-failure/cancelled outcomes. Deferred cancellation after a completion boundary is reported as `succeeded` with an explicit reason.
- Added `GET /api/v1/admin/jobs/{job_id}/events` SSE progress snapshots (capability `admin_jobs`) with a bounded `?once=true` mode; reconnect reads the current snapshot rather than replaying history.
- Tests cover success/batch/progress, transient/permanent failure, running cancellation, timeout and one-shot SSE. External subprocess/NFS cancellation and real handler registration remain open.

### Unreleased — capability-gated review and correction API (S2-01, in progress)

- Added `0013_release_revision`: monotonic Release revision for optimistic editorial corrections.
- Added `src/http/api/admin_catalog.rs` behind the `admin_catalog` capability: open review queue and audited resolve/reject; Track/Release/Artist field-lock list/set/release and Track asset lock; Artist alias creation; scoped accept/reject match decisions; audited Track merge/split; conditional Release classification correction that honors an active classification lock and records an audit row.
- Release DTOs now expose `classification` and `revision`, enabling conditional correction without last-write-wins.
- API tests cover 403 without capability, review resolution, lock set/list/release, classification success/stale-revision/lock conflicts, merge/split, scoped decisions, alias creation and second-account isolation. S2-01 remains open for ingestion alias application, decision/legacy compatibility import/export and playlist/rating state (S4).

### Unreleased — operational job controls (S2-05, in progress)

- Added `0012_operations`: account capabilities and audit, per-type job controls (enabled/paused/concurrency/priority/timeout/retry/batch/revision), durable interval schedules with coalesced occurrence dedupe, job dedupe keys, cancellation requests and a single transient progress snapshot per job.
- Added `src/store/operations.rs`: capability grant/revoke/read, revision-checked control updates, schedule create/update/delete/due-run coalescing, per-kind resource requirements, cancel/retry, progress upsert, job snapshots and audit.
- Job admission now excludes disabled/paused types and honors the per-type control cap and priority delta.
- Added capability-gated admin API (`admin_jobs`): job controls, schedules and run-due, job snapshot, cancel, retry and progress. Missing capability is 403; stale revisions and invalid states are 409.
- Tests cover capability enforcement, paused claims, schedule coalescing/idempotency and cancel/retry/progress. S2-05 remains IN_PROGRESS for worker safe-boundary enforcement, SSE, image/cover variants and the admin UI/role matrix.

### Unreleased — metadata provider contracts (S2-03, in progress)

- Added `0011_metadata_provider`: versioned provider snapshots with checksum/status, normalized positive/negative cache entries, and shared fixed-window request budgets.
- Added `src/metadata.rs`: validated local snapshot documents with bounded typed candidates; atomic snapshot activation that keeps the old snapshot on any validation/insert failure; normalized name/artist/external-id lookup; durable cache with positive/negative TTLs; request-budget enforcement; scoped accept/reject decision filtering; cache-expiry purge.
- No raw provider bodies, credentials, artwork or binary payloads are persisted. Synthetic snapshot tests cover replacement failure, cache hits, budget exhaustion, expiry and subject-scoped decisions. S2-03 remains IN_PROGRESS for the real `DecentDB` adapter/conversion, authorized external providers/terms, artwork, coalescing/circuit state and enrichment jobs.

### Unreleased — multi-volume lifecycle (S2-02, in progress)

- Added `0010_multivolume_lifecycle`: volume placement priority and free-space reserve; media-asset lifecycle `available`/`reclaiming`/`reclaimed`; location `retired`/`reclaimed` states and timestamps.
- Added filesystem free-space probing and priority placement (`select_placement`) that refuses locked/missing volumes or volumes below their reserve.
- Added atomic reclamation: the `available → reclaiming` claim checks pins and preferred references in the same statement; new pins/preferred references are refused during reclaiming; a verified release can return an unreferenced asset to service.
- Added recoverable cross-volume moves: capacity check, copy and digest verification on the target, new verified location generation and old-generation retirement in one transaction, then owner-epoch-fenced reclamation of the old object. A pin/review hold leaves the old generation retired for retry instead of deleting unsafely.
- Added unit/database tests for placement ordering, free-space refusal, move ordering/reclamation, pin/preferred races and one-shot asset reclamation. S2-02 remains open for NAS/container qualification, admin controls and scheduled move/quarantine jobs.

### Unreleased — editorial identity correction (S2-01, in progress)

- Added `0009_identity_correction`: active Artist/Release/Track field locks, a per-Track asset lock, scoped accept/reject match decisions, and a reversible Track-merge journal with favorite/credit provenance.
- Added `src/store/correction.rs`: idempotent lock/release APIs, scoped decision recording, an audited one-transaction Track merge (memberships with intentional repeats, structured credits, immutable assets, preferred reference, favorites and listening events; durable redirect; source retirement) and a journaled split that restores those references, preferences, favorites/events and coalesced credits, removes the redirect and un-retires the source.
- Added database tests for lock scoping/conflict, merge state preservation and split restoration across two accounts, and review-case resolution with an audit note. S2-01 remains IN_PROGRESS: credit-alias/classification workflows, admin API/UI roles and provider enforcement (S2-03) remain.

### Unreleased — secured native API v1 (S1-05, verified at packet scope)

- Added `/api/v1`: bearer-authenticated browse (artists/releases/tracks), release detail with ordered memberships, track detail with preferred asset revision, bounded search, account favorites, direct range streaming and the play-event contract. Every route derives the account from the validated S0-06 session; there is no unauthenticated bypass or embedded UI.
- Streaming serves the selected immutable asset with a strong SHA-256 ETag, supports single byte ranges and `If-None-Match`/`If-Range`, and accepts an explicit `asset` revision so an active playback does not splice bytes after a preferred-media upgrade. Byte serving never records a play.
- Added stable error envelopes (`code`, `message`, optional field details) and an `X-Request-Id` correlation header; list routes are bounded and keyset-paginated by opaque public-id cursors.
- Added optional `MELODEE_DATABASE_URL`: startup connects the database, opens every mounted active/locked volume whose identity marker verifies, and enables the API. The URL is the first secret-bearing setting and is redacted in debug output; an unmounted volume makes only its assets unavailable (503), never a local fallback.
- Added `migrations/0008_listening_event_scope.sql`: client play-event identity is scoped to the listener, so two accounts cannot collide on the same client event id.
- Added `tests/api_v1.rs` (6 tests) plus database tests for explicit-revision streaming and listener-scoped play identity; registered `suite:api_v1` in the gate/CI and `make test-api`.

### Unreleased — CMA/MQS ingestion pipeline (S1-04, verified at packet scope)

- Added `src/ingest/pipeline.rs`: one Release input flows through discover/ready → verified inspection → conservative billing parsing and scoped Artist/Release/Track resolution → S0-03 admission → exact-byte reuse or prepare/publish → one atomic Catalog commit, or a durable review case. Main Artist and Release are resolved lazily so a fully rejected/reviewed input leaves no empty canonical rows.
- Exact-byte duplicate detection uses the source digest **before** conversion; reused audio attaches only the canonical Track and membership. New audio is published through the storage boundary and committed with Track, structured credits, immutable asset, verified location, preferred reference and membership in one PostgreSQL transaction.
- Added scoped Release resolution (title + main Artist + kind; the original year is never replaced by a reissue year) and bounded Track candidate resolution (title + performance Artist) with an in-transaction recheck so competing workers converge on one identity.
- Added a conservative billing parser: only explicit `feat.`/`feat`/`ft.`/`featuring` markers split; `AC/DC`, `Earth, Wind & Fire`, `Simon & Garfunkel` and other punctuation-rich names stay whole, and the source billing is retained on each credit.
- Added `migrations/0007_ingestion_review.sql` and `src/store/review.rs`: required-field/identity failures are retained with stable reasons and normalized missing fields; replay is idempotent and resolution is explicit.
- Added the configured `tests/ingest.rs` suite (6 tests): original/reissue/delta/Virtual Release canonical behavior with no duplicate audio, required-field review without fabrication, same-title/different-Artist separation, concurrent convergence, fingerprint evidence outside the database, and pipeline→capture one-effect replay.
- Added `suite:ingest` to the gate and CI database workflow; `scripts/dev-db.sh run` now forwards explicit cargo arguments for other database suites.
- Added bounded source discovery: embedded tag evidence through `ffprobe`, and CUE/NFO/M3U/SFV/filename parsers with safe limits, no external fetch, no path traversal and no DTD/entity expansion. Field precedence is explicit; contradictory required evidence returns an incomplete description for review instead of silently choosing a value. A single-file multi-segment CUE is detected but not applied to separate files.
- Tagged-directory ingestion, CUE/tag contradiction and featured-billing tests close A59/A02 at suite scope; ingest suite is now 9 tests.

### Unreleased — fingerprint evidence, capture metrics and crash recovery (S1-02/S1-03)

- Added Chromaprint `fpcalc` evidence to `src/media`: bounded analysis, measured tool version, duration and payload digest; the opaque payload is published to `objects/aux/fingerprint/...` and only scalar metadata plus the file reference is stored (`migrations/0006_media_evidence.sql`). A shared fingerprint digest across assets is indexed similarity evidence, not identity.
- Added `Volume::publish_auxiliary` with deterministic, validated, traversal-safe auxiliary paths and owner-epoch fencing; the media suite now covers fingerprint capture/publication and the storage suite covers the auxiliary namespace.
- Added `ingest::admit_media` mapping verified media facts into the S0-03 admission contract, plus bounded process-local six-stage/four-outcome metrics (`src/metrics.rs`), stage timers and structured claim/effect/failure logging.
- Corrected admission: a failed bounded/full decode now makes `AudioStructureValid` contradictory and missing instead of verified; the `truncated_mp3` labelled vector records `missing_fields: ["audio"]` with `audio_invalid`.
- Added a combined publication-before-Catalog-commit crash test: surviving object reuse after a simulated restart, exactly one verified location, one committed effect and idempotent replay.
- Fixed the gate's advisory check on a read-only `CARGO_HOME`: it detects the unwritable home and runs `cargo-deny` against a temporary overlay with a writable advisory lock/checkout, leaving normal homes untouched. CI installs `libchromaprint-tools`; `make test-media` now runs the media suite.

### Unreleased — work execution and source capture (S1-03, verified at spike scope)

- Added `src/ingest`: claim a durable job, create the reporting operation/attempt idempotently, record the claim milestone, commit exactly one effect per operation generation, complete under the claim epoch, and retry transient failures with an incremented epoch while failing permanent ones.
- Database test proves retry idempotency (one effect), successful completion, transient requeue with a higher epoch, and permanent failure.
- Added `media::prepare_and_publish`: one measured step that inspects, applies the preserve/normalize policy, publishes atomically and returns source/output facts, digest, reuse state and elapsed time; the media suite proves the combined step for generated WAV and existing MP3.

### Unreleased — work execution and source capture (S1-03, in progress)

- Added `src/ingest`: claim a durable job, create the reporting operation/attempt idempotently, record the claim milestone, commit exactly one effect per operation generation, complete under the claim epoch, and retry transient failures with an incremented epoch while failing permanent ones.
- Database test proves retry idempotency (one effect), successful completion, transient requeue with a higher epoch, and permanent failure.
- Added `media::prepare_and_publish`: one measured step that inspects, applies the preserve/normalize policy, publishes atomically and returns source/output facts, digest, reuse state and elapsed time; the media suite proves the combined step for generated WAV and existing MP3. Admission mapping and stage metrics remain.

### Unreleased — media inspection, normalization and publication (S1-02)

- Added `src/media`: `ffprobe` inspection with real decode verification, the accepted media plan (valid MP3 preserved without re-encoding; non-MP3 normalized to MP3 320 kbps CBR at 48 kHz with libmp3lame), output re-inspection with profile and duration checks before publication, and atomic publication through the storage boundary with idempotent reuse.
- Added the required `tests/media.rs` suite using generated sine fixtures: normalize/verify/publish/reuse, byte-identical MP3 preservation, malformed and truncated rejection, and no silent upconversion. The gate now fails if `ffmpeg`/`ffprobe` is absent; CI installs FFmpeg.
- Corrected the execution model: `AGENTS.md` and the guide now track implementation, automated verification and real-world qualification independently, and the S1-01/S1-05 circular dependencies are removed. S1-01 is verified through domain/database tests; end-to-end ingestion is S1-04.
- Recorded media qualification debt (packaging licence, wider corpus, streaming/range) without blocking implementation.

### Unreleased — S0 exit record and S1-01 catalog persistence (in progress)

- Recorded the S0 stage exit as PARTIAL with explicit per-gate limits (`design/evidence/implementation/s0-exit.md`); no gate is claimed closed without its evidence.
- Added `0005_accounts_favorites` and `src/store/favorites.rs`: Melodee accounts (no email/credential stored) and canonical Track favorites keyed `(account, track)`. Favorites survive preferred-asset replacement and new Release memberships; set/remove are idempotent. Two database tests, 25 total.
- S1-01 remains IN_PROGRESS: proving the resolver and favorites through the S1 ingestion path (equivalent inputs, path-created homonym, crash/retry) is still required; broader user state is S4.

### Unreleased — job and resource spike (S0-07)

- Added `melodee-domain::jobs`: eight job kinds, four resource classes, revisioned global/per-type/per-resource limits, atomic priority admission, pause/drain, owner-epoch leases, transient/permanent failure classes with bounded attempts, lease expiry that retries then fails and fences the stale worker, and snapshot/restore that preserves running leases.
- Added `migrations/0004_jobs.sql` (limit revisions, jobs, resource requirements, attempts; scalar only) and `src/store/jobs.rs`: `claim_next` reads the current limits and claims one due job with `FOR UPDATE SKIP LOCKED`, re-checking per-type and per-resource counts in the same transaction; completion is conditional on `owner_epoch`; `expire_leases` requeues or fails and increments the epoch.
- Added the required `tests/jobs_flow.rs` suite (5 tests), 8 scheduler unit tests and 2 database tests (unique claims under SKIP LOCKED, stale-epoch rejection, immediate limit revision). V16 remains partial: multi-process pools, surviving subprocess/NFS work, operational controls, schedules and soak are S2-05/S6-01.

### Unreleased — authentication spike (S0-06)

- Added `src/auth`: opaque 256-bit bearer tokens stored only as constant-time-compared SHA-256 digests; session families with rotation, replay detection that revokes the whole family, one-winner concurrent refresh and non-extendable absolute lifetime; single-use challenges for magic link/device/passkey/recovery; and PKCE S256 verification against the RFC 7636 vector. `plain` PKCE is deliberately unsupported.
- Added `getrandom` (already in the resolved graph via SQLx) for OS entropy; tokens contain no claims, so revocation is authoritative.
- Added the required `tests/auth_flow.rs` suite (6 tests) plus 13 unit tests, and recorded the S0-06 threat model, client/flow matrix and explicit gaps: no WebAuthn/OIDC library, no browser/device flow, no recovery, no multi-process durability, no compatibility credential matrix and no independent security review. V06 is partial; V07 is open.
- No HTTP auth surface, cookie policy or UI is added; the API remains headless.

### Unreleased — storage publication spike (S0-05)

- Added `src/storage.rs`: marker-anchored volume identity (a missing or replaced mount is refused, with no local fallback), deterministic content-addressed relative paths, staged publication that re-verifies SHA-256 while streaming and fsyncs file and directory around an atomic rename, idempotent re-publication that re-hashes and never overwrites corrupt bytes, grace-period staging recovery, owner-epoch fencing, and pin/playback-aware reclamation that reports verified bytes once. Path traversal is rejected.
- Added `migrations/0003_storage_publication.sql`: `storage_volume` (status, owner epoch, unique mount path), `asset_location` (one generation one path, one volume path one reference, `objects/`-relative paths, forward-only states with verified timestamp) and `asset_pin` (reason/owner, expiring playback pins). All scalar columns; no binary objects.
- Added `src/store/storage.rs` for idempotent volume registration, location recording and typed conflict, forward state transitions, pin add/remove and unexpired-pin reclaimability; four database tests plus the new required `tests/storage.rs` suite (9 tests).
- Recorded the spike evidence and explicit limits: local filesystem only; NFS/NAS/container semantics, multi-volume moves and throughput remain open under V11. V04/V11 are partial, V12 is open.

### Unreleased — pre-commit gate coverage and completion policy

- Aligned the repository with the tightened `AGENTS.md`: the complete, unfiltered `python3 scripts/do-prechecks.py` run is completion evidence; `--fast`, `--only`, `--allow-offline` and `--allow-missing-tools` are diagnostic only; the agent prepares the checked change and does not create Git commits.
- Gate coverage now spans the workspace: `build`, `clippy`, unit tests and doctests run with `--workspace --locked`, and the `melodee-domain` labelled-vector suite is a required gate suite. Unit execution is now 114 tests instead of 10.
- A required suite or unit run that executes zero tests, and a doctest run with no doctests, now fail instead of passing silently.
- Human verdicts distinguish `FAST PASS` and `FILTERED PASS` from the full gate; the JSON verdict adds `mode`, `full_gate`, `completion_eligible`, `selected_checks` and `reduced_coverage` so a filtered or reduced run cannot be quoted as completion.
- Refreshed only the intentionally changed `AGENTS.md` entry in `MANIFEST.sha256`; reconciled `design/EXECUTION-GUIDE.md` (local-commit examples superseded by the repository-server workflow) and recorded the remaining gate hardening items with owners and due scope in the implementation status.

### Unreleased — reporting contracts (S0-04)

- Added the pure `reporting` module: operation/attempt/effect identity with `(operation, source generation)` idempotency keys; disjoint terminal outcomes with independent audio/membership/metadata dimensions and committed-effect counters; durable milestones with duplicate/out-of-order detection, TTP/TTS rules that exclude reuse and rejected items, and mergeable fixed-bucket duration histograms; a replay-safe in-memory effect ledger; playback event identity and a revisioned qualifying-play policy (fetch/prefetch cannot even be represented, imported history never creates a live play, unknown coverage is explicit); and privacy classes with small-cohort suppression.
- Added metric dictionary version 1 (24 proposed metrics), each declaring grain, unit, source, identity/idempotency key, dimensions, privacy class and retention. Rates are basis points with a published numerator/denominator.
- Added migration `0002_reporting_capture`: operations, attempts, one effect per operation generation (with non-negative, non-zero counters), first-write-wins milestones and listening events unique by client event identity. All scalar columns; no binary objects. Added idempotent store paths, four database tests and reporting unit tests.
- Documented the capture/retention boundary: rollups, snapshots, retention jobs and report APIs are not implemented; V25/V26 are partial and V27 is open.

### Unreleased — required validation and MQS contracts (S0-03)

- Added the pure `quality` module to `melodee-domain`: typed admission facts (source/audio/metadata observations → established mask, missing fields, stable blockers), a versioned append-only 63-bit fact registry with sign-bit/unknown-bit rejection and hexadecimal boundary form, and distinct verified/missing/contradictory/not-evaluated fact status with mandatory evidence sources.
- Added the deterministic metadata rubric (MQS-M): 80 required-context / 20 optional points, integer round-half-up, no stacking for repeated provider claims, zero points plus a reported concern for conflicting evidence, and full authority for explicit locks.
- Added the audio rubric and preferred-asset policy (AQS): integrity as a hard gate, verified lineage separated from nominal bitrate, unknown lineage reported as `None` rather than zero, incumbent retention on ties or insufficient margin, unknown lineage never displacing known evidence, and automatic upgrades **disabled** by the reference policy (a would-be upgrade becomes review until V23 calibration).
- Added policy-revision/freshness contracts: scores are comparable only within one revision; stale and unknown are explicit states and never averaged or reported as zero.
- Added `design/evidence/mqs-labeled-vectors.json` (15 admission, 7 metadata, 6 audio, 7 preferred-asset vectors) executed by `crates/melodee-domain/tests/labeled_vectors.rs`, plus a written calibration plan for V23. No media probing, parser, provider, AI or assessment persistence is implemented; V22/V23 are partial and V24 is open.

### Unreleased — canonical identity and relational contracts (S0-02)

- Added `crates/melodee-domain`, a pure Catalog domain crate (no HTTP, async-runtime, database, filesystem or auth dependency): typed Artist/Release/Track identities, structured Artist credits, Release membership with 1–5,000 positions and disc context, validated display text (1–1,000 Unicode scalar values, no silent truncation) and a non-unique normalized search key, Release year precision, the reserved Various Artists system identity, and a bounded cycle-safe redirect resolver. Its dependency direction is enforced by a new `layering` gate check.
- Added forward migration `0001_catalog_identity`: Artist, scoped alias, typed external identifier, Track, Release with exactly one main Artist, release/track credits, ordered membership, immutable media-asset identity (digest as hex text; physical location deferred to S0-05) and per-entity merge redirects. Reserved Various Artists is seeded with a fixed public identifier shared with the domain crate. No binary column, large object or encoded blob exists anywhere in the schema, including the migration ledger.
- Added a repository-owned forward-only migration runner (`src/store/migrate.rs`) with embedded migrations, a session advisory lock, one transaction per migration and hexadecimal checksum drift detection. It replaces the driver migrator because that ledger stores a `BYTEA` checksum, which the absolute storage rule does not permit.
- Added `src/store/catalog.rs`: evidence-first Artist resolution under a database-coordinated scope (competing workers create one identity; two evidenced homonyms return ambiguity instead of a third Artist or a merge), scoped aliases, accepted external identifiers with retained conflicts, Release/Track/membership/credit writes with typed conflict reason codes, same-Track preferred-asset enforcement and guarded merge redirects.
- Added `tests/database.rs` (12 tests) and the `make test-database` / `make db-evidence` targets backed by `scripts/dev-db.sh`, which creates a unix-socket-only disposable cluster. Both the suite and the footprint script refuse databases whose name does not start with `melodee_test`.
- Pre-commit gate: `suite:database` now runs when `MELODEE_TEST_DATABASE_URL` is set and is reported as an explicit coverage gap otherwise; new `migrations` check (every forward migration is embedded and ordered) and `layering` check (domain crates stay free of web/runtime/database dependencies); the binary-object scan now ignores SQL comments so the rule can be documented without defeating itself.
- Recorded packet evidence, query plans, relation footprint and remaining V02/V04/V05 scope in `design/evidence/implementation/s0-02.md` and the implementation status register. No Catalog endpoint, authentication, ingestion, media processing, UI or deployment is implemented.

### Unreleased — repository bootstrap (S0-01)

- Added the first implementation in `melodee-api`: a single bootstrap crate (library plus thin binary) that is headless, builds with the pinned Rust 1.100.1 toolchain, validates its environment configuration and serves one liveness route (`GET /healthz`). No Catalog, database schema, authentication, ingestion, media processing, UI or deployment is implemented.
- Established separate test entry points: fast unit suite (default), in-process HTTP integration suite, serialized API contract suite, bounded-concurrency smoke and an intentionally failing `test-media` target. Measured reference-machine timings are recorded in the packet record.
- Committed dependency and licence policy (`deny.toml`, resolved licence evidence), a SHA-pinned CI workflow (not yet executed on a hosted runner), a secret-free configuration sample and verified developer commands in `docs/development.md`.
- Recorded scope, requirements, dependency/toolchain/licence evidence, open S0 gates, what S0-02 needs and remaining blockers in `design/S0-01-BOOTSTRAP.md`. V20 is only partially closed; S0 and the project remain incomplete.
- Added `scripts/do-prechecks.py`, the single pre-commit quality gate (toolchain pin, lockfile, design-package manifest, documentation links, repository/credential hygiene, database binary-object scan, formatting, lints, build, unit/doctests, every implemented suite, dependency policy and advisories). CI now runs the same gate. `AGENTS.md` makes a zero-failure run the definition of done; `--fast`, missing tools and planned suites cannot be reported as a pass. The gate streams per-check progress (live elapsed line on a terminal, `RUN`/result lines in CI logs, heartbeat for long steps) and supports `-v/--verbose`. The gate lints its own Python tooling with ruff (`python-lint`, `scripts/ruff.toml`).

## Design baseline history

### 0.2.0 — November 29, 2026

- Preserved the complete 0.1.0 architectural foundation, existing requirement IDs, acceptance cases and validation gates.
- Added accepted MQS and statistics decisions, detailed specs 09/10, ADRs 0007/0008 and associated product/acceptance/validation coverage.
- Defined required Track/Release validation, compact independent fact masks, Melodee Catalog metadata provider, deterministic scoring and independent metadata/audio selection. Legacy C# Track field inventory mapped to normalized CMA ownership.
- Defined reportable facts at the source, precise metric grains, idempotent effects, history coverage, quality-policy versioning, scoped privacy, data retention and operational/reporting performance qualification.
- Integrated both capabilities into the original architecture documents, delivery sequence, glossary, contributor instructions and diagrams. Added a practical S0 starting packet and a machine-readable synthetic test seed.
- Scoring weights, exact technical bounds beyond accepted limits, thresholds, retention periods, final physical schema, dependencies and measured performance budgets remain validation work. No application implementation, external service setup, or production migration performed.

### 0.1.0 — November 28, 2026

Established the Melodee greenfield design baseline from the design conversation and seven supplied reference files. Formalized CMA, canonical user state, Virtual Releases, structured Artist credits, headless application boundaries, storage, duplicate-aware ingestion, native authentication, MQL, migration, operations, and production cutover criteria.

Included Telegram in Core, placed Webhooks in backlog, and required administrator-configurable concurrency for every job type. Made the prohibition on binary objects in databases an unconditional architectural constraint.

Separated accepted decisions from implementation validation gates. Recorded reference-data limitations, safe migration reconciliation, and a staged implementation plan. No application release or production migration is represented by this version.

