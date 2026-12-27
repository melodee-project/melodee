# Changelog

Product-level release notes. Component API detail lives in
[`api/CHANGELOG.md`](api/CHANGELOG.md); the authoritative contract is
[`api/openapi/v1/openapi.json`](api/openapi/v1/openapi.json).

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

## [1.21.0] - 2026-12-27

### Fixed

- Fixed automatic ingestion dropping inferred `Various Artists` main Artist during shared metadata resolution on multi-artist compilations lacking an `ALBUM_ARTIST` tag (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Unified metadata equivalence across `melodee-metadata` and API ingestion so grouped edition/catalog markers, harmless title punctuation/apostrophes (`:` vs `,`, dropped `'`), and co-artist conjunctions/middle initials (`&` vs `and` vs `,`) no longer trigger false `source.incomplete` conflicts, matched multi-track CUE `FILE` references to audio tracks by stem (`.wav` → `.flac`/`.mp3`/`.wv`), and salvaged unescaped inner quotes in CUE `TITLE`/`PERFORMER` lines (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Fixed legacy single-byte sidecar decoding for Latin-1/CP1252 CUE sheets containing standalone lowercase accented words such as Italian `è`, and bumped `INBOUND_SOURCE_REVISION` to `3` so previously held drops re-evaluate once (`ADR-0094`, `ADR-0097`).
- Fixed Curation reference auto-matching and candidate discovery (`auto_match_references_in_tx` and `reference_candidates`) to match across `artist_alias` and `release_alias` with typographic punctuation normalization, edition-folded `canonical_title_key` (`melodee_canonical_release_key`), absent `mb_artist_id` fallback to Artist names and aliases (while keeping strict `mb_release_group_id` non-conflict checks), and single-candidate year-agnostic primary-title fallback when exact-year matching yields zero results (`ADR-0058`, `ADR-0062`, `ADR-0098`, `ADR-0106`).
- Fixed Admin UI flashing on interaction by keeping the authorized shell mounted during background focus/visibility authorization revalidation (`AdminAccessProvider`) and retaining prior table/list results while refreshing via `keepPreviousData` in `useApiResource` across filter, tab, sort, search, and paginated views (`ADR-0032`, `ADR-0033`).
- Fixed Admin UI Overview **Current alerts** to query recent failed jobs (`state=failed`) rather than filtering the active (`queued`/`running`) jobs query so job failures appear under alerts (`ADR-0033`).

### Added

- Added an **Export CSV** button next to **Simulate plan** in Admin UI Curation Reports (`Planner`), exporting `artist,release,acclaim,affected-curations` (`ADR-0109`).
- Added administrative Artist alias list, edit, and delete endpoints (`GET /api/v1/admin/artists/{artist_id}/aliases`, `PATCH/DELETE /api/v1/admin/artists/{artist_id}/aliases/{alias_id}`), full edit/remove management in the Admin UI Artist and Release alias panels, and matching `melodee admin catalog artist alias-list`/`alias-update`/`alias-delete` CLI subcommands (`ADR-0016`, `ADR-0024`, `ADR-0098`).
- Added vinyl side+track numbering (`A1`–`L99` in embedded tags and `A1`/`B1`/`D4` or sibling-backed bare side `A` prefixes in filenames) mapped deterministically to sequential Track numbers during ingestion and local `melodee metadata inspect` (`ADR-0090`, `ADR-0094`, `ADR-0097`).
- Extended ingestion CUE splitting to multi-image releases (2+ LP side images governed by one CUE sheet) with per-file `INDEX 01` segment validation and matching watcher completeness counts (`ADR-0090`).

### Changed

- Redesigned the Admin UI **System Status** page (`/system/status`) to retain the semantic top health cards, consolidate deployment versions and authentication method pills into a balanced two-column layout, surface readiness/contract warnings only when unhealthy, and move contract hashes, API capabilities, and raw metrics into collapsible diagnostics (`ADR-0033`).
- Sorted Admin UI navigation sidebar child items alphabetically across all menu groups (including `Curations` above `Tracks` under Library), and updated `ArtworkPlaceholder` on Curation detail views to render the built-in Melodee release placeholder image instead of a generic icon (`ADR-0033`, `ADR-0109`).

## [1.20.2] - 2026-12-26

### Added

- Added sortable columns (`Curation`, `Source`, `State`, `Completion`, `Wanted`, `Updated`) to the Admin UI Curations index table (`/library/curations`) (`ADR-0109`).
- Added a **Delete Selected** bulk Release deletion action and typed confirmation dialog (`DELETE`) on the Admin UI Artist detail Releases panel so administrators can permanently delete multiple checked Releases (and optionally their exclusive Tracks) in one confirmation (`ADR-0048`).
- Added agent-ergonomic catalog workflows in the CLI: `melodee admin catalog artist inspect` (resolves an Artist by UUID or name with Artist/Release aliases and optional Curation cards), idempotent `--if-missing` alias creation, batch `melodee admin catalog alias-apply --dry-run|--yes`, and `melodee admin curation confirm-candidate`/`reject-candidate` (`ADR-0024`, `ADR-0098`, `ADR-0106`).

### Fixed

- Added icons and semantic tones to the **Curation reports** Overview KPI cards (`Active Curations`, `Recognized Releases`, `Fully satisfied`, `Outstanding`, `Pending identities`, `Completed Curations`, `Wanted`), updated `MetricCard` to omit the `.kpi-icon` container when no icon is provided so empty icon squares no longer appear, and made the **Curation reports → Progress** tables (`Daily completion` and `Recent fulfillment`) sortable by every column (`ADR-0109`).

## [1.20.1] - 2026-12-25

### Added

- Added a **Recheck missing** action on both the Admin UI Curations index (`/library/curations`) and Curation detail pages to enqueue catalog and alias reconciliation (`POST /api/v1/admin/curations/reconcile`) and refresh the view (`ADR-0106`, `ADR-0109`).
- Added a **Link to catalog Release** search/UUID picker dialog in the Admin UI (accessible from Curation detail rows/cards and the Curation Reference page) so operators can manually link a missing or mis-matched Curation entry to any catalog Release, automatically adding missing `curation`-scoped Artist and Release aliases when the Curation text differs from the catalog Artist name or Release title (`ADR-0098`, `ADR-0106`, `ADR-0109`).

### Changed

- Updated Curation import and reconciliation matching to use both `artist_alias` and `release_alias` (in addition to primary Artist names and Release titles) when resolving unambiguous catalog matches, and allowed year-less Curation references (`original_year` omitted) to auto-link when a single unambiguous Artist and single unambiguous live Release match (`ADR-0098`, `ADR-0106`, `ADR-0107`).
- Linked matched Curation detail entries directly to their catalog Release detail page and hid the `Wanted` toggle on neutral `In library` entries (renaming the neutral toggle action to `Mark wanted`) so owned releases do not appear marked as wanted (`ADR-0109`).

### Fixed

- Fixed Curation cards on the Release and Artist detail **Curation Lists** panel (`CurationMembershipPanel`) to display each Curation's cover image instead of the Release's cover image, omitted redundant default `In library` / `Neutral` badges on those cards, and updated the Curation detail **Match** column to show catalog link state (`Linked` / `Not linked`) (`ADR-0109`).
- Fixed `In library` Curation detail tab filtering against `inLibrary` instead of `in_library` so owned releases list when clicking the tab, pre-filled `Edit metadata & weight` with the Curation's current values and accepted blank/omitted `weight` on `PATCH /api/v1/admin/curations/{id}`, preserved explicit import `title` values on JSON imports and placeholder updates, and displayed the staged `Title` on the import review screen (`ADR-0107`, `ADR-0109`).

## [1.20.0] - 2026-12-25

### Added

- Added Personal Access Token (PAT) CLI ergonomics (`melodee auth whoami`, authenticated `melodee auth status --verify`, `melodee auth revoke-self --yes`, and PAT terminology across Auth UI, Admin UI, and CLI docs) plus complete CLI parity for all CLI-applicable `/api/v1` endpoints (`melodee auth contacts`, `melodee account`, `melodee artwork owner`, `melodee chart`, `melodee server catalog-stats`, `melodee artist relationships`, `melodee track random`/`stream`, `melodee playback presence-set`/`presence-clear`, and `--kind artist|release|track` listener state, favorites, ratings, dislikes, and pins) (`ADR-0024`, `ADR-0030`, `ADR-0031`).
- Added single-step CLI Curation creation and custom cover image attachment (`melodee admin curation import --apply --cover-file|--cover-url --yes`, `melodee admin curation apply --cover-file|--cover-url`, `cover-upload`/`cover-fetch`, extended metadata flags, stdin `--file -`, auto-slugified `--source-key`, and `melodee admin artwork ... curation`), and fixed `inputKind: "json"` plus early metadata validation in the API (`ADR-0100`, `ADR-0106`, `ADR-0107`, `ADR-0109`).
- Added custom Curation cover artwork upload, URL fetch, delivery (`POST /api/v1/admin/artworks/curation/{curationId}`, `GET /api/v1/artworks/curation/{curationId}`), owner inventory filtering (`ownerKind=curation`), and the **Cover** action + custom-cover display on the Admin UI Curation detail page (`ADR-0106`, `ADR-0109`).
- Added administrative Curation sources, reviewable imports from URLs, pasted text and bounded CSV/TSV/JSON/Markdown/HTML/XLSX input, immutable editions, reference matching and reversible merge/split, shared Wanted/Ignored preferences, qualification policies and the deduplicated missing-Releases report with exact four-column CSV export (`ADR-0106`–`ADR-0109`).
- Added global and selected-cohort Acclaim reports with boundary ties and exact micro-point explanations, Release/Artist Curation membership cards, Curation overview/completion/appearances/by-Artist/missing-Artist/decade-genre/overlap/source/progress reports, per-account saved views, deterministic acquisition-budget planning, and authorized reconciliation/recalculation requests (`ADR-0106`–`ADR-0109`).
- Added discovery-only reference candidate review (`confirm-candidate` / `reject-candidate` with persistent rejections across reconciliation), `curation_missing_summary` aggregate maintenance, `occurrences` and `editionIds` in consolidated missing JSON, bounded JSON paging (`limit`/`offset`) alongside streaming four-column CSV export, and ignored-reference exclusion in adjusted Curation completion (`ADR-0106`–`ADR-0109`).
- Added the Admin UI Curation surfaces: navigation, Curations index, Curation detail with pre-tab counts, table/grid views, Wanted and Ignored controls, metadata/weight editing, edition history and archive/restore, import review, sources and refresh schedules, Missing & Wanted with reference merge/split, Release and Artist Curation cards, Acclaim report and explanation drawer, extended Curation reports, saved views, acquisition planner and qualification-policy preview (`ADR-0106`–`ADR-0109`).

### Changed

- Removed the five-minute recent-authentication step-up gate across all API endpoints while retaining active interactive-session isolation, CSRF/same-origin checks, and server-side capability enforcement (`ADR-0110`, superseding `ADR-0102`).

### Fixed

- Added database migration `0127` (`media_asset_digest_lookup_idx`) and rewrote `catalog::digest_owners` and `catalog::asset_facts_by_digest` to use indexed `UNION` lookups rather than scanning `media_asset`, eliminating >1s slow-query ingestion warnings (`ADR-0057`).
- Fixed unmatched Release entries on the Admin UI Curation detail page (table and grid views) rendering the Curation's custom cover instead of a neutral Release cover placeholder (`ADR-0109`).
- Enabled WebP (`image/webp`) across all remaining image upload and URL fetch paths, including manual artwork URL fetches, automated provider artwork fetches, account avatar uploads/downloads, and Admin UI/CLI avatar workflows (`ADR-0049`, `ADR-0096`, `ADR-0100`).
- Fixed Admin UI HTTP 422 error display to surface server validation messages, disabled `Publish revision` when a Curation draft has unresolved diagnostics, and added an `Edit input` action to return to the source form with entered text preserved (`ADR-0107`, `ADR-0109`).
- Fixed `GET /api/v1/admin/curation-imports/{importId}` omitting unset `metadata.extensions` rather than serializing `null`, matching the pinned OpenAPI `CurationMetadata` schema (`ADR-0109`).
- Fixed Curation CSV/delimited and Paste Text imports to auto-detect common delimiters (`|`, `,`, `\t`, `;`), accept `Album` and `Band`/`Performer` header aliases, return actionable parsing errors and row-level diagnostic values, and surface HTTP 400 validation details in the Admin UI (`ADR-0107`, `ADR-0109`).
- Fixed Curation membership cards so active memberships carry current status rather than historical labels while archived or older-edition memberships are marked historical (`ADR-0106`).
- Fixed `reports/acclaim` to honor `limit` when `includeBoundaryTies` is false and to rank peers by contributing Curation count (`ADR-0106`, `ADR-0108`, `ADR-0109`).
- Fixed Admin UI two-decimal Acclaim formatting and adjusted completion percentages so incomplete collections never display `100%` and `partial` Releases do not inflate adjusted completion (`ADR-0106`, `ADR-0108`).
- Improved Curation URL fetches to try every validated DNS address with bounded timeout errors and full SSRF revalidation (`ADR-0106`, `ADR-0107`, `ADR-0108`).
- Normalized Windows-1252 C1 bytes (`0x80`–`0x9F`, such as `0x92` curly
  apostrophes) in embedded ID3v2 text tags and improved CP1252 legacy
  sidecar decoding for single accented Latin words (`ADR-0090`, `ADR-0097`).

## [1.19.0] - 2026-12-23

### Fixed

- Fixed EAC "gaps appended" `.cue` track-to-file binding, made malformed/unsafe
  `.m3u`/`.m3u8` playlists non-fatal during ingest discovery, selected the
  audio-matching `.cue` when multiple `.cue` files exist, expanded title
  equivalence for trailing release-year and hyphenated numeric catalog markers,
  raised `AUTO_INGEST_MAX_DEPTH` from `4` to `6`, and bumped
  `INBOUND_SOURCE_REVISION` to re-evaluate previously held drops (`ADR-0090`,
  `ADR-0094`, `ADR-0097`).
- Fixed `GET /api/v1/tracks/random` (both seeded and unseeded modes) to
  deduplicate eligible Tracks by canonical song `(primary artist,
  canonical_title_key)` so duplicate/remaster/compilation rows for the same
  song appear at most once per Shuffle Mix session, and spaced repeated artists
  and releases apart so consecutive tracks do not share the same artist or
  release (`ADR-0061`, `ADR-0105`).

### Added

- Added a **Library records & highlights** section to **Reports → Statistics**
  backed by `GET /api/v1/admin/reports/highlights`: Artist with most Releases,
  Artist with most Tracks, Release with most Tracks, Longest Release, Longest
  Track, Oldest & Newest Release, Most Played Artist, Most Played Release, and
  Most Played Track (all clickable to jump straight to their detail page).
- Tightened `AudiobookClassifier` so `"part"` only matches numbered audiobook
  segments (`Part01`, `Part 01`) instead of falsely excluding music EPs with
  Roman-numeral track titles (e.g. `01 - Part I: Realization`).
- Fixed single-file `.cue` + `.flac` image ingest so container-level embedded
  `TITLE`/`ARTIST`/`TRACKNUMBER` tags on the monolithic audio file no longer
  conflict with individual split `.cue` tracks, and recognized `"Various"` as a
  Various Artists marker.
- Treated trailing parenthesized/bracketed/braced catalog numbers (e.g.
  `(BVCM-35132)`) and edition/region/format markers (e.g. `[Japan]`,
  `(Deluxe Edition)`, `(Remastered)`) as equivalent release-title markers during
  ingest, preferring the clean embedded title over a marker-suffixed CUE/directory
  title instead of failing with a `release_title` conflict.
- Added `MELODEE_AUTO_INGEST_PURGE_EXTENSIONS` for immediate inbound file
  purging by extension (supporting dotfiles like `.blackbeard-album` and
  extensions like `m4b`, `pdf`, `resume`; rejecting audio extensions) with
  bottom-up recursive pruning of emptied directories, editable live in the
  Admin UI under **System → Configuration** without restarting the API.
- Improved inbound metadata fallback during ingest: parses leading full-date
  directory prefixes (`YYYY.MM.DD — Title`, `YYYY-MM-DD - Title`), climbs past
  numbered grouping folders (`01 — Albums`, `02 — Misc`) to recover the Artist,
  infers `"Various Artists"` when a directory has multiple distinct track
  Artists and no `ALBUMARTIST`, and falls back to exact unambiguous Artist
  matches in the local MusicBrainz mirror for new/unlinked Artists.
- Added `ep`, `single`, and `remix` as supported Release classifications across
  the schema, API, OpenAPI contract, ingestion/MusicBrainz mirror mapping, and
  Admin UI.
- Added drag-and-drop Release merging on the Artist detail Releases grid:
  dragging one Release card onto another highlights the target and opens the
  Release merge preview dialog pre-populated with both Releases.
- Added clickable column-header sorting (**Release**, **Year**, and
  **Classification**) to the Artist detail Releases table view (with
  `aria-sort` state and sort direction indicators).
- Added a **Search On** dropdown button on Artist and Release detail pages to
  open searches on configured search engines (**Google**, **DuckDuckGo**,
  **Brave**, and **Bing** by default), with an in-app **Configure search
  engines…** dialog to add, reorder, remove, or reset engines.
- Added a unified **Reports → Statistics** page (`/reports/statistics`) in the
  Admin UI consolidating system-wide catalog, qualified play counts, live
  listening, artwork & playability coverage bars, 7d/30d/90d ingestion trend
  charts, storage & media lifecycle charts, jobs, quality reviews, external
  providers, and local MusicBrainz mirror statistics with one-click JSON export.
- Added human-readable candidate validation details (`outcomeDetail`) to artwork
  search targets so the Admin UI (both the Artist/Release Artwork panel and
  per-Release batch results) and API logs explain why a candidate image was
  rejected (for example, dimensions below the minimum floor, aspect ratio out of
  range, or unsupported media type).
- Added `python3 scripts/system.py update --candidate` for one-command
  production updates with mandatory pre-update `db-backup` + `pg_restore -l`
  archive verification, automatic `.env` image pin syncing from
  `versions.lock.json`, image pull, and compose restart.
- Added `python3 scripts/release.py plan|cut` to automate independent SemVer
  (API) and CalVer (Admin UI, Auth UI, CLI) release preparation, and enabled
  automatic multi-arch GHCR image publication in `publish-images.yml` on `v*`
  tag pushes.

### Changed

- Changed `MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS` to default to `0`
  (unlimited) for free artwork providers and forwarded it in `compose.yaml` /
  `.env.example` so overnight artwork discovery no longer blocks interactive
  **Find all missing covers** runs at 1,000 requests/day (`MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS=0`
  still disables paid Brave calls by default).
- Moved Artist **Relationships** from a narrow Curation side panel into its own
  full-width **Relationships** tab under **Curation**, added a **Search related
  Artist** modal dialog with selectable search results, made **Evidence
  summary** optional when creating an Artist relationship, and displayed
  **Member of** / **Members** / related Artist cards inside the Overview
  **Identity** panel whenever relationships exist (`ADR-0016`).

### Fixed

- Fixed **Dismiss result** on the Artist detail Releases artwork-search banner
  so clearing `?artworkBatch=` immediately hides the dismissed batch instead of
  retaining stale `useApiResource` data.

## [1.18.0] - 2026-12-22

### Added

- Added **System → View Logs** in the Admin UI (`GET /api/v1/admin/logs`,
  requires `admin_jobs`) providing a searchable, level/component-filterable,
  paginated view of unified Melodee server logs from a bounded in-memory tracing
  ring buffer (`MELODEE_LOG_BUFFER_CAPACITY`, default `10000`, secrets
  redacted; never stored in PostgreSQL per D36, `ADR-0016`, `ADR-0073`).
- Made API and Admin UI pagination sizes configurable via
  `MELODEE_DEFAULT_PAGE_SIZE` (default `25`) and `MELODEE_MAX_PAGE_SIZE`
  (default `100`, up to `1000`), advertised through `/api/v1/capabilities`
  (`defaultPageSize`, `maxPageSize`) and applied across all Admin UI list views,
  including Artist Detail releases (`ADR-0016`, `ADR-0073`).
- Added a **Find MusicBrainz Release** button and dialog on Release detail pages
  (disabled until the main Artist has a MusicBrainz ID) that pre-filters by the
  Release title (normalizing smart quotes/apostrophes and dashes), lists up to
  2,000 of the Artist's releases from the local `melodee_musicbrainz` mirror,
  saves the selected MusicBrainz Release and Release Group IDs, records the
  MusicBrainz title as a `musicbrainz` Release alias when it differs from the
  Release title, fills missing Release/Track metadata, and automatically fetches
  the cover from Cover Art Archive (following `*.archive.org` CDN redirects) when
  the Release has no artwork (`ADR-0104`, `ADR-0016`).
- Native playlist lists can opt in to bounded dynamic count summaries with
  `includeDynamicCounts`, adding optional `resultCount` and `hasMoreMatches`
  fields that reuse the per-request bounded summary path without creating
  evaluation sessions; static and policy-less rows omit both fields, and a
  summary failure omits counts instead of failing the list. The new
  `playlistListCounts` capability advertises the opt-in contract.
- `GET /api/v1/tracks/random` now accepts `seed` and `cursor` for deterministic
  seeded pagination with a filter/account-bound `nextCursor`; the existing
  no-seed selection remains one-shot with no cursor. The new
  `seededRandomPaging` capability advertises seeded paging.
- Explicit native playback presence is available through `PUT` and `DELETE
  /api/v1/playback/presence`. Clients supply a per-occurrence `playbackId` and
  cumulative `playedMs`; new occurrences replace the device's row, delayed
  operations for replaced or cleared occurrences are ignored through bounded
  tombstones, and completion/skip/stop clears the live row. Presence
  never creates a `listening_event` and `POST /api/v1/plays` remains the terminal
  play fact. Admin Now Playing shows optional listened time and scrobble-threshold
  status, the `nativePlaybackPresence` capability advertises the contract, and
  native streams can opt out of inference with `X-Melodee-Presence: explicit`
  (`ADR-0105`, refining ADR-0071, ADR-0038 and ADR-0082).
- Optional local MusicBrainz PostgreSQL mirror (`ADR-0104`, refining
  `ADR-0100`): operators can configure `MELODEE_MUSICBRAINZ_DATABASE_URL` to
  point at a separate logical PostgreSQL database (such as
  `melodee_musicbrainz`, excluded from Melodee catalog backups), sync
  MetaBrainz full-export and Cover Art Archive dumps via the new
  `musicbrainz_sync` background job with atomic `mb_staging` → `mb_live` swaps
  and automatic post-import archive deletion (`MELODEE_MUSICBRAINZ_KEEP_ARCHIVES=false`),
  monitor stats and trigger reimports from the new **API & Integrations →
  MusicBrainz Database** Admin UI page, look up and save Artist MBIDs via the
  new **Find MusicBrainz ID** dialog on Artist detail pages, and use the local
  mirror first for artwork identity resolution, Wikidata QID lookup, and
  ingestion metadata enrichment when an Artist already has an accepted
  MusicBrainz ID.
- Artist and Release detail pages now expose top-level **Edit artist** and
  **Edit release** buttons opening revision-checked edit dialogs that cover all
  editable canonical fields plus artwork provider identifiers (`musicbrainzId`
  and `wikidataId` on Artists; `musicbrainzReleaseId` and
  `musicbrainzReleaseGroupId` on Releases), accepting either bare IDs or pasted
  MusicBrainz/Wikidata URLs (ADR-0100, ADR-0016).
- When an Artist artwork search completes with `artwork.identity.required` and
  no MusicBrainz Artist ID is stored yet, Admin UI opens a guided dialog to
  supply the Artist's MusicBrainz ID and immediately re-run the missing-cover
  search (ADR-0100).

### Changed

- Artist detail Releases (`GET /api/v1/artists/{artist_id}`) are now sorted by
  `originalYear` descending (most recent first, oldest last), with deterministic
  title/id tie-breaking and matching keyset pagination.
- Removed the five-minute recent-authentication step-up requirement from
  administrative catalog curation, merge, review, lock, alias and artwork
  mutations so already-authenticated administrators with the governing
  capability are not prompted to re-authenticate during catalog work; account,
  security and storage-administration mutations retain step-up (ADR-0102,
  amending ADR-0072, ADR-0074, ADR-0086 and ADR-0087).

### Fixed

- Fixed Cover Art Archive candidate parsing (`ADR-0100`): accept integer `id`
  fields returned by the live Cover Art Archive JSON API (previously dropped as
  non-strings) and upgrade `http://coverartarchive.org/` / `http://archive.org/`
  image URLs to HTTPS before downloading.
- Improved local MusicBrainz mirror artwork resolution and diagnostics
  (ADR-0104): stripped the `cover_art_archive.` prefix when importing Cover Art
  Archive dump tables, added single-Release-Group title fallback when exact
  track counts differ, bypassed stale non-local `ambiguous` identity cache rows
  when `mb_live` is ready, cleared stale `ambiguous` rows after each sync, and
  added structured per-target `INFO` logging to `artwork_search`.
- Fixed flaky **Now Playing** presence inference across Native API, OpenSubsonic
  and Jellyfin clients (ADR-0071): cached `304 Not Modified` stream validations
  and OpenSubsonic/Jellyfin stream requests now refresh presence; tiny 1–2 byte
  metadata probes (`bytes 0-1`) are ignored; mid-stream `Range` chunks estimate
  playback position proportionally and preserve `started_at` instead of resetting
  the clock; interactive sessions key by stable `family_id` so token rotation
  does not create duplicate rows; and `POST /api/v1/plays` clears presence when
  the currently playing Track finishes, skips, or is interrupted.
- Added inline bounded retry (up to 3 retries for `Retry-After` ≤ 5 s) and
  stopped tripping the host circuit breaker on MusicBrainz `503` rate-limit
  responses with `Retry-After`, plus updated the MusicBrainz `User-Agent` to
  include the project URL so **Find all missing covers** completes reliably
  under MusicBrainz's global rate limiter (ADR-0100).
- Manual artwork URL fetching (**Upload / URL → Fetch Artwork**) now follows
  up to five HTTP redirects while revalidating HTTPS, URL credentials, the
  optional host allowlist, public-IP DNS resolution and pinned sockets on every
  hop, allowing Cover Art Archive `/front` and CDN-redirected artwork URLs to
  fetch cleanly (ADR-0103, amending ADR-0096).
- Improved MusicBrainz Release identity resolution so multi-release Artists
  without a manually accepted `musicbrainz` ID automatically corroborate their
  Artist MBID from 2+ Releases before resolving a Release, and multiple
  identical-tracklist pressings in the same Release Group and Artist MBID
  resolve cleanly instead of being discarded as ambiguous (ADR-0100).
- Allowlisted and validated the ADR-0100 artwork provider configuration
  variables (`MELODEE_ARTWORK_PROVIDERS`, provider API keys, budgets,
  concurrency, nightly schedule and quality-floor settings) in
  `scripts/system.py` and documented them in `config/api.env.example`, so
  operators can enable external artwork providers in `config/api.env` without
  failing deployment validation.
- Surfaced clear status notices in Admin UI's Artist Releases panel when an
  artwork search completes with disabled or unready providers
  (`artwork.provider.disabled` / `artwork.provider.not_ready`), and rendered
  polling errors instead of hiding them silently (ADR-0100).

## [1.17.0] - 2026-12-22

### Added

- The maximum accepted artwork source-image size is now a per-server
  configuration, `MELODEE_ARTWORK_MAX_BYTES` (1–536870912 bytes, default
  52428800 = 50 MiB). It applies to catalog artwork uploads, account avatars and
  fetched artwork; the bundled edge receives the same value, and the API
  advertises the effective bound as `maxArtworkBytes` in its capabilities
  response so Admin UI and CLI validation follow the server (ADR-0101, amending
  ADR-0049 and ADR-0096).
- Artwork providers can now rank candidates by configurable preferred sizes
  and limit per-provider concurrency per worker process
  (`MELODEE_ARTWORK_REMOTE_*_PREFERRED_*`, `MELODEE_ARTWORK_PROVIDER_CONCURRENCY`).
- Artwork targets retain a durable per-provider attempt history with the
  provider outcome, reason code and retry delay, including credential, budget
  and cached no-match blocks.
- Artwork discovery and replacement management (ADR-0100). Artists and Releases
  can be filled or replaced through durable worker batches; results survive
  navigation and reload, manual uploads always win, and a removable owner lock
  can prevent automated changes. Imported imagery carries a purpose (front,
  back, booklet, packaging, disc, label, matrix, artist portrait/logo or
  unknown), provenance and optional visual identity. The Admin UI adds
  Find cover / Find Artist image, Find replacement, revision restore, rejected
  image exclusions, cross-page Release selection, all-missing discography work,
  independent multi-select of additional Artist gallery images, configurable
  local/remote per-purpose quality floors, worker-queued review-only
  alternatives with polling, server previews and explicit selection, and a
  bounded “Find missing artwork” schedule with preview, run-now, pause/resume,
  cancellation and last-run totals. Review candidates are held only in API
  process memory for 30 minutes and are never written to PostgreSQL or managed
  storage; no candidate is published without an explicit operator choice.
- Owner artwork inventory/detail now expose recorded provider provenance
  (provider, attribution, decision evidence and confidence), and the Admin UI
  shows it for the current image and previous revisions alongside dimensions and
  source kind.
- Local recovery now keeps losing Artist portrait candidates as gallery
  additional images while not storing losing Release front candidates as
  additional art; front thumbnails retain front purpose for last-resort use.
- The Admin UI Operations/Schedules page now shows artwork provider mode,
  credential configuration, readiness, sanitized reason and configured request/
  nightly limits from the artwork provider-status endpoint.
- Interactive alternative search now queries enabled providers in either
  automatic or review-required mode within budget; every returned candidate
  still requires explicit selection.
- Local artwork recovery now captures each file's discovery identity at scan
  time and verifies it at read time, so a file replaced between listing and
  reading is rejected instead of published.
- Source-provided MusicBrainz ids from `melodee-metadata.json` or embedded
  MBID tags are preserved as expiring proposed evidence, never accepted
  canonical ids. Their provider use requires MusicBrainz corroboration;
  malformed or unsupported ids are ignored.
- ART-09 recovery now also runs when source description rejects a malformed,
  oversized, over-bound or incomplete source: existing owners recover valid
  local artwork from directory metadata and a bounded audio scan while the
  source rejection and audio outcome remain unchanged.
- Nightly artwork worker runs now stop admitting work after the configured
  runtime cap (default 120 minutes) and defer the remaining pending targets for
  the next available run, in addition to the nightly owner cap.
- Active owner/purpose provider lookups are serialized through target claiming
  while pending targets from multiple batches remain visible; a second target
  waits without being dropped, and explicit replacement targets are claimed
  first.
- Nightly admission no longer suppresses owners solely because an unexpired
  lookup-cache row exists; the manager rechecks provider/evidence keys so changed
  identity, local evidence or provider configuration can be reconsidered.
- Identity-evidence publication checks now match cached proposed evidence and do
  not require a proposed row for accepted canonical identities. Artist logo fills
  work alongside an existing portrait, and purpose locks now block automatic
  additional artwork as well as automatic primaries.
- Classifier directory ownership now uses whole-word `band`/`artist`/`portrait`
  markers, matching local recovery's directory boundary.
- Review-alternative selection now rechecks the identity evidence used by the
  review search and records an `incorrect` exclusion for the replaced image when
  the operator supplies that reason.
- Provider failures, not-ready providers and transport-level candidate failures no
  longer collapse into a complete no-suitable-image result: they defer or need
  review, and deferred/needs-review decisions are cached for the nightly preview.
- Repeated conclusive provider no-match cache entries now expire after 30 days
  instead of remaining at the initial seven-day window.
- Newly committed Releases now run classifier-backed local recovery after
  commit, so named Release covers and thumbnail fallbacks can fill a missing
  primary instead of being stored only as additional art.
- Manual replacement searches now bypass negative provider cache entries, Artist
  logos are always additional artwork rather than primary images, the owner
  panel no longer treats an additional image as the current primary, and
  artwork-directory boundaries no longer match ambiguous markers inside words.
- ART-09 recovery now tries a readable embedded front before promoting a local
  thumbnail as a last-resort Release primary.
- Local classification now normalizes typographic apostrophes/quotes for named
  cover matching, recognizes `mini-` thumbnails, preserves thumbnail fallback
  status, and never promotes a generic front name inside an Artist-scoped
  directory to a Release cover. The supplied 140 inbound cases now run as an
  executable acceptance harness.
- Candidate image download failures now preserve provider `Retry-After` delays;
  the manager records the delay and retries at that time instead of immediately
  falling through to the next candidate.
- Nightly discovery now skips owners with active locks, pending/running fill
  targets, deferred evidence or conclusive no-match cache entries, and the
  nightly preview reports the cached count.
- Legacy-purpose migration backfill now relabels only primary rows; existing
  additional gallery rows keep the unknown purpose. Artwork search jobs allow a
  second concurrent worker so interactive work is not queued behind a nightly
  batch.
- Review-only alternatives now reject an owner/purpose pair that the durable
  search path does not allow, such as a Release `artist_logo`.
- ART-09 missing-primary checks now consider the required purpose, not any
  primary role, and embedded fronts must meet the configured local floor.
- Restoring a retained WebP original now uses the catalog-upload decoder instead
  of the JPEG/PNG-only generic path.
- Artwork publication now rechecks the worker attempt lease and the current
  proposed identity evidence under the owner lock; stale attempts or changed
  evidence return a stale publication and reclaim staged files.
- Provider rate-limit and unavailable responses now honor a valid numeric
  `Retry-After` header, persisting the bounded delay instead of always waiting a
  fixed five minutes.
- ART-09 local recovery now also extracts a safely readable embedded front image
  from the source audio files when no local file cover exists, before the audio
  pipeline can reject the Tracks and exit without a normal report.
- Every provider search and candidate image download now counts against the
  shared per-provider request budget.
- Artwork search submission accepts an optional `Idempotency-Key` header. A
  replay with the same key and request returns the existing batch and does not
  enqueue a second worker job. The Admin UI reuses a key for failed retries and
  the CLI accepts `--idempotency-key`.
- The nightly missing-artwork preview now separates eligible, locked, already
  pending and deferred owners instead of reporting only the raw backlog.
- Local artwork recovery now prefers conventional front names in established
  order (`cover`, `front`, `albumart`, `album`, `art`, `folder`) and uses natural
  numeric ordering within each set before selecting a primary.
- Missing-artwork reports now require a current primary of the owner's required
  purpose (Release front, Artist portrait), matching scheduled/summary counts.
  Failed artwork targets that are waiting for their retry time now schedule a
  durable follow-up worker job, so manual and nightly retries actually execute.
- Ingest now queues bounded missing-artwork search batches for existing and
  newly committed owners after local artwork recovery when an automatic image
  provider is ready. Active fill targets coalesce repeated ingests; queueing
  itself never waits on a provider. The durable job resource-requirement insert
  was corrected so `artwork_search` jobs can actually be enqueued (ADR-0100).
- The CLI `admin artwork` surface adds durable search submission/status/cancel,
  nightly preview/run, provider status, Artist totals, identity evidence,
  purpose lock/unlock, revision restore, exclusion revocation and queued
  review-only alternatives with status/preview/select (ADR-0100).
- Optional local-first artwork providers for Cover Art Archive (Release and
  verified Release Group), fanart.tv, TheAudioDB and verified
  Wikidata/Wikimedia Commons. Providers are disabled by default, configured
  through typed environment variables, use shared daily request budgets and
  never run on ingestion, page-read or playback paths. Brave is always
  review-only, requires a provider key and explicit request/spending allowance,
  and cannot be configured for automatic publication. No credentials are
  required for a fully local deployment (ADR-0100).
- Optional bounded MusicBrainz identity resolution for Releases and Artists
  that lack an accepted identifier. A Release requires exact title/Artist,
  compatible classification and the complete local Track sequence; an Artist
  requires at least two independently matching Releases or a verified accepted
  Artist identifier. Proposed evidence is fingerprint-scoped, expires after 24
  hours, is never written as an accepted canonical identifier and is recorded in
  publication provenance. The owner artwork panel shows the proposed evidence
  and expiry read-only. Ambiguity remains under review (ADR-0100).

- Nightly previews now include a per-owner-type missing/eligible/locked/pending/
  deferred/cached breakdown in the API and Schedules panel.
- Artwork search batches now report per-owner-type scanned/admitted/filled/
  replaced/unchanged/skipped/failed/needs-review/remaining totals, per-provider
  totals, and separate enumeration-complete and lookups-complete flags.

### Fixed

- Batch provider totals attribute failed, skipped, pending and review targets to
  their latest durable provider attempt instead of always reporting them as
  local; unchanged totals now count the actual unchanged outcome codes.
- An unresolved owner image request now remains visible across navigation
  through a per-owner local record and offers Retry and Dismiss controls until
  the operator clears it.
- A nightly-slot tick now yields when a queued or running batch job already owns
  the active batch, preventing overlapping sweeps from resetting live targets;
  restore-after-pruning now has executable API proof.
- The artwork provider status now exposes each provider's supported purposes,
  required identifiers and the effective per-purpose provider order, and the
  Schedules provider panel shows them.
- Owner artwork inventory now supports a role filter, and the Admin UI loads
  primary history separately so newer gallery rows cannot hide retired primary
  revisions from History and Restore.
- Artwork owner locks now serialize with publication under the same advisory
  lock, batch cancellation shares the publication's batch-row lock, nightly
  cursors advance past starved owners and reset on exhaustion, and exact
  additional bytes deduplicate across purposes.
- Text-only MusicBrainz Release resolution now requires the Artist to be
  verified by an accepted Artist MBID; a name or alias alone no longer resolves
  the Release.
- Transient artwork retries now add bounded deterministic jitter, and a
  MusicBrainz `broadcast` release group no longer satisfies a studio match.
- The artwork-search submission contract now declares the `202 Accepted`
  receipt the API returns; Admin UI validation, CLI operation metadata and
  generated consumers were refreshed.
- Nightly admission is now checked against the current clock, so the configured
  runtime cap stops work mid-run; explicit refresh priority applies only to
  replacement intent, not manual fills; MusicBrainz resolvers honor rejected
  candidate decisions and source release-group conflicts.
- Artist identity resolution now compares the resolved artist MBID with
  source-proposed artist evidence on the artist's releases; a differing result
  becomes a recorded conflict rather than identity.
- Ingested Release classification now derives from the source release-type hint
  (Live, Compilation, Soundtrack and cast markers are preserved), and ART-09
  text resolution requires a compatible local Release classification.
- MusicBrainz text resolution now searches approved Release and Artist aliases
  and accepts candidates matching those aliases; alias changes invalidate the
  identity-resolution cache fingerprint.
- MusicBrainz release resolution now vetoes a candidate whose release or artist
  MBID conflicts with the source-proposed evidence, recording the conflict
  instead of promoting the differing identity.
- A running automatic fill now yields when an explicit refresh for the same
  owner/purpose arrives, and checks again before local or provider publication.
- Legacy gallery ownership uses bounded filename tokens, so names such as
  `confront.jpg` or `frontier.jpg` no longer become Release gallery images.
- ART-09 accepted-ID lookup honors rejected match decisions, and an explicit
  replacement claim now yields only after higher-priority refresh work for the
  same owner/purpose.
- Decoded artwork dimensions now apply EXIF/display orientation before
  validation, matching the autorotated derivatives.
- Legacy cover discovery respects the Release-root approved-directory boundary;
  nightly admission backfills unused Artist/Release capacity up to the combined
  limit; and negative-cache evidence keys include provider policy configuration
  so quality, host, credential-presence and limit changes reconsider misses.
- Nightly sweeps resume with a fresh two-hour window on the next local date after
  a cutoff. The configuration audit view exposes the full artwork-provider
  setting set, and the ADR review-retention decision, API implementation status
  and CLI coverage matrix are current.
- The Artist coalescing delay is read from configuration; revoking an
  exclusion invalidates the negative lookup cache; review searches honor the
  shared credential block; and the nightly two-hour window is anchored to the
  durable batch start.
- Gallery replacements now deduplicate against every active additional image,
  so one candidate cannot replace two selected gallery rows.
- MusicBrainz resolver retry delays are preserved; nightly slots catch up a
  missed previous local date; owner loss during publication skips the target;
  and search detail paging correctly reports `hasMore` at the 200 limit.
- Rejected-source fallback reads trusted sidecar names only from bounded regular
  files without following symlinks; the Release Group edition guard is shared
  by every group-based provider.
- Preferred-size ranking now prioritizes candidates that meet the preferred
  dimensions before undersized ones; review searches share the provider
  concurrency limit; queued provider work uses track corroboration; explicit
  wikidata modes are honored; group-based providers share the edition guard;
  rejected-source fallback uses trusted sidecar names.
- Primary replacements consider eligible local additional artwork before remote
  providers. Release Group representative art is skipped for edition-distinguished
  Releases, and text-only Release matching requires ordered track-sequence
  corroboration with reissue-year tolerance.
- Artwork search previews now apply the same target, owner and Artist
  discography validation as submission. The Wikidata provider is configurable
  through `MELODEE_ARTWORK_PROVIDERS`, review-mode candidates stay on provider
  destinations, and rejected-source recovery queues missing remote work.
- Fallback source resolution now prefers readable audio tags over directory
  clues, and text-only Release matches require track-sequence corroboration
  when both sides have tracks.
- Automatic provider candidate downloads are limited to each provider's
  destination hosts unless an explicit allowlist is configured. An explicit
  `wikidata` mode controls Wikidata QID lookup, and replacement targets that mix
  primary and additional expectations are rejected. Source-rejected ingestion
  retries when local artwork recovery reports a transient change.
- Artwork provider-attempt history now has a 90-day retention lifecycle and a
  failed attempt write is logged instead of silently dropped.
- Cached Release Group and Wikidata evidence is used when the MusicBrainz
  resolver is disabled or unavailable. Candidates rejected during provider
  processing now record a reason and leave a 7-day negative cache; not-ready
  providers also record a durable attempt.
- A poor-quality replacement now requires measured high-frequency detail
  improvement in addition to the existing dimension and pixel-area thresholds;
  an enlarged low-detail copy is sent to review.
- A transient local artwork file change now audits the recovery and retries
  the ingest job so the stabilized file can be recovered. When the MusicBrainz
  resolver defers, accepted-ID providers still run before the target is
  deferred.
- A transient MusicBrainz identity-resolver outage now defers the artwork
  target with a retry delay instead of turning it into review or ambiguity;
  conclusive no-match and permanent provider outcomes keep their previous
  behavior.
- The nightly preview now uses the same evidence-key/provider-prefix cache
  filtering as admission and reports deferred owners as eligible for retry.
- Exhausted nightly passes now reset their keyset cursors so the next pass
  revisits earlier owners. Terminal target failures no longer advertise a retry
  delay. Artwork panels refresh after restore and after an upload from the
  shared page, and bulk searches display per-Release target states and
  outcome reasons. Provider status now respects the request allowance and
  labels review-only readiness.
- A source MusicBrainz id accepted on another Owner no longer falls back to an
  unrelated un-ID'd name match. Post-commit artwork extras exclude the reserved
  system Artist and local thumbnails. The nightly preview's eligible count now
  excludes conclusive cached misses and shows the cached total; the provider
  list follows configured order and labels review-only readiness. Manual,
  replacement, review and run-now artwork jobs carry interactive priority.
- Retrying an artwork search after a transient enqueue failure now resumes the
  durable batch and re-enqueues the missing worker job instead of permanently
  returning a cancelled batch.
- Local thumbnails are not retained as additional artwork beside a real front,
  and an unreadable current primary is reported as a storage-integrity failure
  before replacement rather than being silently replaced. A cached Release Group
  must reference the accepted Release id before reuse.
- Local artwork files that change or vanish between discovery and read are
  recorded as transient local outcomes and left to the normal stabilization/
  provider retry; local classifier marker matching is token-bounded, packaging
  keeps descriptive suffixes, and Release titles colliding with sticker or
  technical names become ambiguous instead of excluded.
- A new artwork worker attempt immediately recovers running targets abandoned
  by a crashed attempt, so a quick restart no longer wedges a batch. The
  Find missing artwork schedule surface can cancel an active sweep, and manual
  uploads check the authoritative current primary on click before warning.
- Source sidecar/tag MusicBrainz ids are corroborated through MusicBrainz before
  they can drive Cover Art Archive, fanart.tv, TheAudioDB or Wikimedia; an
  uncorroborated source MBID is ignored. Accepted Release ids without a Release
  Group id resolve the group and can fall back through CAA group. Nightly
  admission now skips conclusive misses even with the MusicBrainz resolver
  enabled and reconsiders an owner when a newer identity resolution appears.
- New `MELODEE_ARTWORK_ARTIST_COALESCE_SECONDS` delays queued Artist portrait
  provider work (default 0). The shared ArtworkPage now includes the full
  Find/review/restore/provenance panel.
- MusicBrainz release candidates whose Artist MBID conflicts with the local
  Artist's accepted MBID are rejected. The local recovery scan budget now
  classifies named Release fronts with the Release and Artist names, so a named
  front cannot be crowded out by preceding scans.
- The shared artwork page now resolves the authoritative current primary
  instead of the first non-retired gallery row, so newer additional images no
  longer replace the primary preview. MusicBrainz title/artist queries escape
  quotes and backslashes instead of deleting them; packaging evidence (Back,
  Disc, Booklet and similar) now precedes generic release-title front matching;
  and release-root candidate precedence is preserved over approved cover roots.
- Local recovery uses the actual sniffed format (including WebP), rejects
  corrupt bytes, built-in placeholders and blank images, and an active-nightly
  unique index serializes concurrent Run-now/scheduler sweeps.
- Bulk artwork submissions now keep stale expected selections as skipped batch
  targets and continue with the remaining targets, showing exactly which ones
  changed instead of failing the whole request.
- Added `MELODEE_ARTWORK_PROVIDER_MAX_SPEND_MICROS`, a configurable daily
  per-provider spending cap; requests that would exceed the cap defer instead
  of being sent.
- System/Various Artists releases no longer receive guessed local Artist
  artwork from artist.jpg/band.jpg; the Release cover still recovers.
- Provider retry delays are measured from the target attempt's failure time
  rather than the start of a long batch.
- Manual Run-now uses the nightly sweep trigger, refuses to overlap an active
  nightly batch and respects the conclusive negative cache.
- Artwork validation now rejects image bytes whose actual JPEG/PNG/WebP format
  disagrees with the declared media type.
- Replacing a manually supplied image through Find replacement now shows a
  confirmation warning.
- Legacy current artwork without a visual fingerprint now lazily computes and
  persists one from its stored original before exclusion or quality checks, so
  re-encoded equivalents are still recognised.
- Provider identity now respects scoped reject match decisions for proposed and
  accepted MusicBrainz/Wikidata identifiers; a rejected identifier cannot drive
  Cover Art Archive, fanart.tv, TheAudioDB or Wikimedia lookups.
- Poor-quality replacements now require a same-composition candidate with at
  least a fourfold pixel improvement; weaker improvements are sent to review
  instead of replacing the current image.
- The nightly scheduler resumes an already-active nightly batch instead of
  starting a second sweep for the next date.
- Provider retry delays (rate limits, 5xx, storage retries) are now stored as
  absolute retry times, so deferred targets honor the delay instead of retrying
  immediately.
- Graceful worker shutdown or job cancellation now schedules a follow-up for
  pending manual, selected, replacement and ingest batches as well as nightly
  ones.
- Bulk Find images and Find all missing cover submissions now use idempotency
  keys; manual uploads warn before replacing current artwork; Artist Overview
  explains that a credited/shared Release cover updates everywhere.
- Wikimedia Commons candidates now require a recognized free license and record
  the per-file license and attribution.
- Accepted external ids now take precedence over cached proposed identity
  evidence. ART-09 owner resolution withholds publication when the matched owner
  carries a conflicting accepted MusicBrainz id, and primary artwork candidates
  have a separate bounded scan budget from other images.
- A running-target uniqueness rule and short claim-time advisory lock replace
  the long-lived lookup transaction; provider work no longer holds a database
  transaction open across network calls.
- Nightly admission skips conclusive no-match cache rows whose evidence key
  matches the current provider configuration (when the MusicBrainz resolver is
  disabled); changed evidence keys remain eligible for reconsideration.
- Artwork provider JSON and candidate fetches now consult and update the shared
  host circuit, and invalid provider credentials create a global one-hour block
  so other owners do not retry the same rejected credentials. The provider
  status endpoint reports the blocked credential state.
- MusicBrainz request spacing is now coordinated across workers through a
  shared database reservation, and release-group cover fallback is skipped when
  a Release edition identifier is already known.
- ART-09 owner resolution and missing-artwork queueing now consider accepted
  MusicBrainz IDs and Artist/Release aliases in addition to names.
- Artwork exclusion read/write failures now fail the target instead of silently
  losing an incorrect-image decision or bypassing existing exclusions.
- A worker timeout or shutdown no longer cancels a durable nightly batch; its
  pending targets remain resumable, and `MELODEE_ARTWORK_NIGHTLY_MAX_MINUTES` is
  bounded by the two-hour job timeout.
- Replacement reasons now default to no reason. Only an explicit Incorrect-image
  choice records a durable exclusion; other or omitted reasons leave the image
  eligible.
- Cached proposed identity evidence is honored for Artists and review searches,
  not only Release searches.
- Valid local artwork is now recovered during manual and automatic ingestion
  even when every Track is rejected, corrupt or otherwise produces no audio
  report (ART-09, ADR-0100). Existing Artist and Release owners are resolved
  read-only; a recovered cover or portrait never fabricates catalog entities,
  changes audio disposition, clears a review, creates a success receipt or
  authorizes source cleanup. Recovery stays inside the Release root, ignores
  unrelated nested Release directories, and includes direct children of approved
  cover roots. Replays do not duplicate artwork revisions.

- Local artwork classification no longer treats every `Spectrum`, `Frequency`
  or `Tracks` filename as technical analysis, and no longer guesses Artist
  ownership from substrings such as `Bandicoot` or bare numbered files in an
  Artist directory. Technically named files inside explicit analysis directories
  are still excluded. Automatic cover imports now use the conditional publication
  path, so an intervening manual upload always wins. Provider downloads reject
  mislabeled non-JPEG/PNG bodies. Failed search targets retry up to three times
  with their durable next-attempt time, and explicit manual searches bypass the
  negative lookup cache. Confirmed compilations recover their Release cover even
  when the system Artist owns the Release, without attaching guessed Artist
  imagery; the Admin UI reads the authoritative current primary.
- NFO sidecar ingestion is more robust for common scene and numbered-tracklist
  quirks: trailing durations in `[mm:ss]`, `(mm:ss)`, `[hh:mm:ss]` and separated
  forms no longer become part of track titles; numbered lines accept bracketed
  positions such as `[01]`/`(01)` and `|` separators; XML NFO `<track>` elements
  and XML headers followed by a plain tracklist are parsed as tracks; and per-track
  `Artist - Title` NFO lines are matched
  against known track Artists so they no longer create false `track_title`
  conflicts with embedded tags (ADR-0090, ADR-0094, ADR-0097).
- Replaced cover artwork is now visible immediately across the Admin UI. The API
  owner artwork route (`/api/v1/artworks/{owner_kind}/{owner_id}`) revalidates
  against its content ETag instead of holding a five-minute freshness window, so
  a page that loaded a cover moments before an edit can no longer be served the
  stale cached image after navigating back to it (ADR-0016).
- The Artist and Release detail artwork panels now always show the owner's
  primary artwork; an additional legacy image (ADR-0054) can no longer be
  selected as the current cover in place of the primary.
- Legacy single-byte sidecars whose bytes decode identically under CP1251 and
  CP1252 (for example a `0x96` en dash in a CUE `REM COMMENT`) are now decoded
  and ingested instead of being rejected as encoding-ambiguous; the shared
  decoder labels them `CP1251/CP1252 shared`. Genuinely ambiguous legacy files
  still fail safely (ADR-0094, ADR-0097).
- File Inspector diagnostics for an undecodable legacy sidecar now name the
  competing CP1251 and CP1252 code pages and the byte offset and source line of
  the first differing byte instead of showing only a generic
  `encoding.ambiguous` explanation.

### Changed

- The Artist detail page shows the Artist's primary artwork in its Overview,
  matching the Release detail page. The artwork panel moved from the Curation
  tab; the dedicated artwork management page is unchanged.
- The Artist Overview Release filter is now server-side and cover discovery
  targets the full discography. Additive artwork-search, provider-status, lock,
  restore and exclusion administration operations were added to the API
  contract without removing or redefining published `/api/v1` operations
  (ADR-0016, ADR-0100).

## [1.16.0] - 2026-12-19

### Added

- Sidecar metadata discovery now includes parsers for whipper (`whipper.log`),
  dBpoweramp (`dbpoweramp.log`), CUETools/CUERipper (`cuetools.log`), PLS
  (`playlist.pls`), XSPF (`playlist.xspf`), MD5/SHA-1/SHA-256 checksum
  manifests (`checksum`), FLAC Fingerprints (`ffp`), LRC synchronized lyrics
  (`lyrics.lrc`), FFmetadata (`ffmetadata`), and CDRDAO TOC sheets (`toc`),
  plus scene NFO, CTDB `.accurip`, ReplayGain quality text, and CUE
  `REM DISCNUMBER` support (ADR-0097).

### Fixed

- Fixed sidecar detector collisions and decoder edge cases in
  `melodee-metadata`: CP1252/ISO-8859-1 single-byte plausibility scoring,
  INI/CTDB bracket headers no longer misdetected as malformed JSON, whipper YAML
  no longer misdetected as SFV, checksum manifests no longer misdetected as
  headerless M3U, rip-log `TrackFile` claims preserved, CUE `INDEX 01` monotonic
  check preserved across tracks, and incomplete XML NFO markup reported as
  `PARTIAL` (ADR-0097).

### Added

- The Admin UI now has a **File Inspector** under Ingest. An administrator can
  drag or choose one sidecar (CUE, NFO, M3U/M3U8, SFV, LOG, TXT or JSON) and see
  its decoded-file statistics, recognized release fields and tracks or entries,
  parser diagnostics, and the limits of what was checked. The API parses the
  bounded file with the ingest parsers in request memory; it is not stored,
  enqueued, logged as content or applied to a Release. The tool requires
  `admin_storage` (ADR-0099).
- Search now reports the complete number of matching Artists, Releases and Tracks
  for the query, independent of the requested page size or result-type filter. The
  Admin UI shows these totals in its summary and result panels and keeps reporting
  the total while continuation pages are loaded. The counts use the same rules as
  the results, including allowlisted Artist and Release aliases and bounded Artist
  relationship discovery (ADR-0016, ADR-0063, ADR-0098).
- Release aliases are now administrable on the Release curation page. Operators
  can add, change and remove scoped alternate names; native search finds a Release
  through its aliases without changing its title, identity or Track memberships.
  Alias management requires the server-issued `admin_catalog` capability and
  changes are audited (ADR-0098). Merge transfers unique aliases and deletion
  removes them.
- The CLI now exposes the same Release alias administration and read-only
  server-side sidecar inspection: `melodee admin catalog release
  alias-list|alias-add|alias-update|alias-delete` and `melodee admin ingest
  sidecar-inspector|sidecar-inspect FILE` (ADR-0098, ADR-0099).
- Offline sidecar diagnostics (ADR-0097): `melodee --parse-sidecar FILE` and
  `melodee metadata parse-sidecar FILE` report the recognized application,
  selected parser, extracted values with source lines, ignored values, conflicts
  and next action without a server or audio. Companion commands list parsers,
  inspect or generate a release contribution, validate legacy/v2 metadata and
  run a bounded recursive coverage scan. Outcomes and exit codes are documented
  in the [sidecar guide](docs/metadata-discovery.md).
- One shared, bounded metadata engine for API discovery and local diagnostics.
  EAC layouts observed in supplied samples (legacy, 0.99, 1.0 beta, 1.5, 1.6 and
  1.8) and XLD samples are recognized separately from EZ-CD and the conservative
  generic log fallback. Extraction dates no longer establish release years.
  Strong conflicts remain visible, generated or ordinary v2 documents cannot
  grant correction authority, and unsafe references and DTD entities are refused.
  Automatic ingestion stages the canonical document outside watched inputs,
  validates/reads it back for Release and Track construction, and cleans up on
  success, error and cancellation without changing watcher or receipt
  signatures.

### Changed

- Legacy user-state import now treats a native Track that is longer than the
  legacy recording as positive duration evidence, so remasters and re-releases
  resolve when the title and primary Artist match exactly and one candidate
  remains; a native Track up to 2 s shorter is still acceptable. Legacy
  reconciliation reports candidate hints using the same duration rule
  (ADR-0011, ADR-0041; owner instruction, 2026-12-19).

### Fixed

- Creating an Artist alias that already exists in the same scope now returns a
  conflict response instead of an internal server error.

## [1.15.0] - 2026-12-18

### Added

- Opt-in public listener profiles (ADR-0095) at `/user/{profileKey}` and
  `/user/{verifiedEmail}`. Owners control visibility, display name, tagline,
  display email, website URL and avatar through the new self-service API; the
  anonymous Auth UI page shows a bounded public-safe listening projection and
  never exposes devices, sessions, credentials, account settings or contacts
  other than a selected displayed email.
- Additive API surface `GET/PATCH /api/v1/profile/settings`,
  `POST/DELETE /api/v1/profile/avatar`, `GET /api/v1/public/profiles/{identifier}`
  and `GET /api/v1/public/profiles/{identifier}/avatar`, plus the anonymous
  `/user/{identifier}` Auth UI route, edge routing, identifier log redaction and a
  public-profile rate limit. The 1.15.0 contract is 246 paths /
  303 operations / 134 administrative operations / 395 schemas.
- WebP artwork uploads for Artist, Release, Track and Playlist: the API accepts
  `image/webp` on catalog artwork upload, the Admin UI accepts `.webp` files, and
  the CLI sends `.webp` files as `image/webp`. Stored originals keep their media
  type while 100/250/500 px delivery derivatives remain JPEG. Account avatars and
  provider artwork fetch remain JPEG/PNG only (ADR-0016, ADR-0049-C04).
- Artwork URL fetch now downloads any public HTTPS image URL by default, so
  release, artist, Track and Playlist artwork can come from search, CDN or label
  image URLs without listing every host. `MELODEE_ARTWORK_PROVIDER_HOSTS` remains
  an optional restriction (loopback HTTP is accepted only for an explicitly
  allowlisted test host), with credential rejection, disabled redirects,
  private-address blocking, 10 MiB bounds, JPEG/PNG validation and the existing
  derivative/circuit pipeline; client-policy rejections do not open the host
  circuit (ADR-0096).

- The Artist Overview now places Releases in the wide main column as a
  thumbnail grid with a Table alternative, a missing-artwork filter and an
  explicit `No artwork` card state. Listener state moves to a compact right-rail
  panel; Identity and Field locks remain in their established reading order.
  Release summaries add the authoritative `hasPrimaryArtwork` signal
  (ADR-0054, ADR-0016) so the missing state is not inferred from a placeholder
  image.
- The Admin UI **Releases** and **Artists** views are server-sorted. Releases
  sort by Updated (default, newest first), Created, Main Artist, Release or
  Original Year and show Created and Updated timestamps; Artists sort by Created
  (default, newest first) or Artist and show Created. `GET /api/v1/artists` and
  `GET /api/v1/releases` add optional `sort` and `direction` parameters, opaque
  sort cursors and optional `createdAtMillis`/`updatedAtMillis` response fields;
  omitting the new parameters preserves the historical order and public-id
  cursor (ADR-0016). The 1.15.0 contract keeps 246 paths / 303
  operations / 134 administrative operations / 395 schemas.

### Changed

- Admin UI list filters and sort controls changed in quick succession are merged
  into one URL update instead of one overwriting the other; cursor and Previous
  state still reset on every filter change.
- The public profile is a purpose-built allowlisted projection, not a redacted
  copy of the private profile aggregate. The profile key is a stable non-secret
  identifier; verified-email URLs resolve only while the profile is public. The
  Admin UI does not gain a profile-editing form; the API is the contract for a
  user-facing profile-editing application.

## [1.14.0] - 2026-12-18

### Added

- Inbound operators can unstick source directories from Admin UI → Ingest →
  Inbound diagnostics: **Retry now** enqueues ordinary ingest and refreshes
  watcher state, **Ignore / quarantine** skips the path without deleting media,
  **Unignore / re-discover** clears scan state, and **Save metadata & retry**
  writes a bounded `melodee-metadata.json` override (title, artist, year and
  track mapping) before retrying. The diagnostics show source policy revision,
  stable-handled/ignored status, ignored root-file categories, residual
  directories and excluded audiobook counts, backed by the additive
  `POST /api/v1/admin/storage/inbound/actions` operation (ADR-0094).
- Review cases are deduplicated to one current open case per
  source path/subject/reason; successful ingestion and review reconciliation now
  refresh watcher state so fully committed sources leave the drop automatically,
  and resolving or rejecting a review re-arms its source (ADR-0089, ADR-0094).

### Changed

- Metadata parsing now recognizes `Artist (YYYY) Title` directory shapes,
  multi-disc/part filename forms (`CD1_1`, `1-03`, `...-Part01`), legacy CP1251
  CUE/sidecar text, more tolerant CUE metadata lines, inverted `Last, First`
  artist billing and harmless `CDS`/`CD`/`EP`/`Single`/`LP` title markers
  (ADR-0094). Inbound scanning/consumption/state/classification and metadata
  parsing are split into focused components coordinated by managers.
- Scan stability is revisioned so parser/extractor improvements re-evaluate old
  terminal failures once; audiobook/spoken-word sources and `.m4b` containers are
  classified/reported with stable reasons instead of looping as generic
  `source.incomplete` failures.

## [1.13.0] - 2026-12-16

### Added

- `/admin/ingest/inbound` now shows open-review feedback for each directory and
  file row. A read-only diagnostics dialog explains why media is not being
  processed: open review reasons with missing fields, affected review cases with
  links to the review detail page, the exact watcher/ingest state for the
  selected path, and the latest watcher scan summary including ignored loose
  drop-root audio. The new path-scoped API operation
  `GET /api/v1/admin/storage/inbound/reviews` requires both `admin_storage` and
  `admin_catalog`, normalizes inbound-relative and absolute review paths against
  the volume inbound root, and bounds entries/reviews per request (ADR-0093).
- The CLI adds read-only
  `melodee admin storage inbound-reviews --volume <id> [--path …] [--limit N]
  [--review-limit N]` for the same diagnostics operation, with local bounds and
  path validation.
- The API contract advances additively to `1.13.0` (one new administrative
  operation and six new schemas; no existing operation or field is removed or
  redefined).

### Changed

- The release verification workflow now verifies each candidate tree once
  through one aggregate PR gate, fail-closed change scoping (contract-only
  consumer checks and a lock-only release gate), trusted verified-tree reuse on
  `main`, and deterministic lock-digest PR creation via
  `scripts/release_lock.py` (ADR-0092, amending ADR-0075 C05/C06). Full
  component gates still run for source, build, dependency and test changes;
  unknown paths and CI/release-tooling changes force the full matrix, and
  security analysis remains a separate required workflow.

### Fixed

- Automatic-ingest scans no longer treat the drop root itself as a release when
  loose audio files are present directly in it. Loose drop-root audio is ignored
  and reported in the scan audit (`rootAudioFilesIgnored`) while the scanner
  continues descending into release subdirectories, so unexpected root-level
  files cannot hide the entire drop (ADR-0004, ADR-0055).
- Review reconciliation now records unresolved/missing source attempts on the
  same durable backoff state and excludes sources with a queued or running
  ingest job (ADR-0089-C06). Vanished historical review paths can no longer
  starve the bounded reconciliation batch and block current open reviews from
  being re-evaluated after code upgrades.

## [1.12.0] - 2026-12-16

### Added

- Automatic ingestion now splits single-file CUE + lossless image albums natively in Rust into
  per-track 320 kbps / 48 kHz MP3s and completes missing release/track metadata
  from CUE, JSON sidecars, all M3U/M3U8 playlists (`#EXTINF`, `#EXTALB`/`#ALBUM`,
  `#PLAYLIST`, `#EXTART`/`#ARTIST`, `#EXTDATE`/`#DATE`, `#EXTYEAR`/`#YEAR`),
  EAC/XLD/EZ-CD logs (UTF-8/UTF-16), plain-text NFO and DR/quality tracklists,
  embedded tags (release-date aliases and `;` multi-artist values), filename
  schemes (`01 - Title`, `02. Title`, `Artist - Album - 01 Title`,
  `076 .Artist. Title`) and structured directory/ancestor names: braces,
  `(YYYY, Label)`, dotted and leading years, `Artist - YYYY - Album`, CD/disc
  folders, reversed nested Title/Artist folders and VA/QOBUZ.VA markers.
  Typographic quote/dash/whitespace differences no longer cause false metadata
  conflicts. The manual operator pre-splitter is no longer required and is
  superseded (ADR-0090). This also improves the source-metadata evidence used to
  resolve `source.incomplete` reviews.
- Automatic-ingest scans now remove truly empty directories from the watched drop
  bottom-up, bounded per scan and fail-closed, while keeping the drop root, hidden
  trees and non-empty parents (ADR-0091).
- The open review queue now heals itself. A bounded reconciliation job re-evaluates
  sources that still carry an open review against the current ingestion code, and any
  successful ingest closes the source's stale review automatically with an explanatory
  note. Backlogs opened before the ADR-0085 release-year discovery fallbacks shipped —
  and any future extractor improvement, or an operator media edit — are picked up on the
  next cycles without waiting for a release (ADR-0089).

- Release verification adds `make release-check` for hosted-CI-only surfaces:
  the fuzz build/smoke run on the pinned nightly toolchain and website component
  content freshness, so release PRs catch those surfaces locally.

## [1.11.1] - 2026-12-14

### Added

- Hosted CI now fuzzes the API's untrusted-input parsers. Eleven `cargo-fuzz`
  targets under `api/fuzz/fuzz_targets/` cover CUE, NFO, M3U and SFV sidecars,
  file-name guesses, MQL queries and keyset cursors, genre tags, the featured-
  artist and search-key normalizers, dynamic-playlist import documents and legacy
  listener-state exports. A `fuzz` job in the API workflow builds them with a
  dated nightly and AddressSanitizer and runs each from its seeds for a bounded
  time on every push and pull request; `make -C api fuzz` runs them locally. A
  found crash fails the job and is kept as an artifact; it is never suppressed.
- A new `analysis` workflow runs `gitleaks` 8.30.1 (checksum-verified, no action
  dependency) over every commit a push or pull request adds against a reviewed
  `.gitleaks.toml`, and CodeQL for TypeScript/JavaScript, Python and GitHub
  Actions (Rust relies on clippy, `cargo-deny` and the fuzz targets). The
  configuration's allowlist is covered by tests that plant a credential in every
  component and require it to be detected. The whole Git history was scanned
  clean when the configuration was adopted.
- The API gate gains a `release-metadata` check (`scripts/openapi-baseline-test.py`)
  that runs the release metadata tool against a disposable copy of the real
  artifact and requires an ordinary release to be recorded as a MINOR or PATCH
  release over the previous *published* contract, with its governing ADR cited.

### Changed

- Hosted CI now runs all eleven database-backed API suites
  (`dynamic_playlists`, `drop_janitor`, `auto_ingest`, `auth_failure_recovery`
  and `object_ownership` were previously reported by the gate as coverage gaps
  and never executed in any workflow, while the run still showed green). The API
  tag-verification job now also runs its "Full precheck gate" step with a
  disposable PostgreSQL so every declared suite executes (ADR-0075 C07).
  `scripts/ci-hardening.py` fails the root gate when a declared suite, or a fuzz
  target, has no workflow step.
- The duplicate Admin UI design kit at the repository root (`design/design-kit/`,
  229 files) was removed. It was unreferenced, had drifted from the maintained
  `admin-ui/design/design-kit/` and still pointed at the pre-consolidation
  repository. `tests/test_repository_layout.py` keeps the single copy.
- `docs/installation.md` now warns, at the prerequisites, that a watched inbound
  folder consumes its content and deletes video files by default (ADR-0050), and
  `api/docs/development.md` records why migration identifiers `0063`–`0069` are
  permanently unallocated.

### Fixed

- The release metadata tool (`api/scripts/openapi-baseline.py`) applied the
  first-official-baseline wording to every release, so the published 1.10.0 and
  1.11.0 artifacts each call themselves "the first official … release baseline"
  and describe the tagged, deployed contract before them as "never published",
  with `supportedPublicVersions: []`. The tool now requires an explicit
  `--release-kind`, records an ordinary release as a release over the published
  previous contract, cites its ADR, and refuses contradictory input. The
  published records are preserved as released; `api/docs/api-versioning.md`
  records the correction.
- `scripts/ci-hardening.py` reported a correctly SHA-pinned sub-action
  (`github/codeql-action/init@<sha>`) as a mutable reference.
- The API Compose healthcheck comment no longer asks to verify `curl`/`wget`
  against the published image: the runtime image installs `curl` and the
  Dockerfile declares the same healthcheck.
- Automatic ingest no longer strands release directories that yield no usable
  audio: such a directory now opens a review case reporting the missing `audio`
  evidence. Previously the case recording failed on a non-whitelisted
  pseudo-field and the failure was swallowed, so the directory failed silently,
  was never consumed from the drop and never appeared in the review queue.
  Review-recording and audit failures in this path are now logged.
- The stale-review reaper (ADR-0083) now resolves inbound-relative review
  source paths against the active storage volumes' inbound trees before
  deciding a source is gone. Directory-level review cases store inbound-relative
  paths, which previously never resolved from the worker's filesystem root, so
  an eligible case could be closed as "source no longer exists" while its
  source directory still existed — contrary to ADR-0083-C05. Track-level
  (absolute) paths are unchanged, and any non-`NotFound` result still leaves
  the review open.
- Automatic ingest now retries a release directory whose content changed after
  its watcher job failed or was cancelled. The ADR-0055 stable-handled skip
  previously covered every terminal failed directory, including ones that
  changed afterwards: the quiescence gate's defer recorded the new signature as
  seen, and the next scan treated the directory as stable and skipped it before
  it could be re-enqueued (ADR-0051). Only directories unchanged since the
  terminal job are skipped, so the per-scan budget protection is preserved.

## [1.11.0] - 2026-12-14

### Added

- Reusable Artist and Release cards now show artist artwork and identity, and
  Release title, main Artist, Track count, year and runtime. They appear on the
  Release detail and Release artwork pages; the Artist card opens Artist detail.
- Artist and Release detail pages have Curation tabs. Release metadata (title,
  kind, classification, original year and main Artist) is edited together in a
  revision-checked dialog. Release curation can also run a bounded featured-artist
  repair that skips locked, ambiguous or concurrently changed Tracks.
- Administrators can merge one Release into another (ADR-0086). The target keeps
  its metadata and main Artist, Track memberships move with the established
  conflict rules, Track artist credits are preserved, and differing main Artists
  are allowed. A review dialog must be confirmed before any change, and a
  confirmation based on a stale preview is refused. Each merge is audited and a
  Release merges history shows the source snapshot and Track decisions.
- Artist and Release merges now use a target chooser followed by a separate review
  dialog with Cancel and Confirm. The confirmation phrase was removed and the
  reason is optional.
- Operators can pre-process a single-file CUE + lossless image release with
  `scripts/ops/split-cue-albums.py`: a dry-run-first splitter that creates
  per-track 320 kbps/48 kHz MP3s with the tags Melodee needs, then unlinks the
  CUE, CUE rip logs and source image only after verification while keeping
  artwork and NFO sidecars (ADR-0088).

### Changed

- Featured-artist suffixes in Track titles (`feat.`, `ft.`, `featuring`) are
  extracted into featured-artist credits and removed from the title (ADR-0087).
  Titles with a missing closing parenthesis at the end are handled; ambiguous
  names and annotated clauses are left for review.
- Artist merge previews are treated as read-only by recent-authentication
  enforcement, so selecting a target no longer fails as a sensitive operation.
  The final merge still requires a recent sign-in.
- Notification settings are a two-tab page with Notifications and Notification
  Preferences. Profile views show the selected account's custom avatar. System
  navigation no longer contains My profile.
- Storage volume detail shows every published volume field, authoritative
  location and byte inventory, and links to the volume's assets. The Artwork page names its Release and shows its Artist and
  Release cards. System Doctor's Failed, Warnings and Not configured cards have
  icons, and System status leads with a compact readiness and deployment summary.

- Excluded (spoken-word) content can be deleted from the drop with the opt-in
  `MELODEE_SPOKEN_WORD_DELETE=true` (kept by default), known downloader residue
  dotfiles no longer block the janitor, and a video-only directory is never touched
  (ADR-0084). The drop now resolves to one of
  three outcomes: music ingested and removed, residue deleted and removed, or video
  left alone.
- Release-year discovery now reads `(YYYY)`, trailing brackets, `-YYYY`/`_YYYY` and
  up to two parent directories when CUE, NFO and tags carry no year (ADR-0085).

## [1.10.0] - 2026-12-14

### Changed

- Stale reviews now close themselves (ADR-0083): a review whose source file has
  been gone for a week is closed with a note instead of waiting in the queue
  forever, so Open reviews reflects decisions that can actually be made.

### Added

- Android and other native clients receive Track display context directly on
  Track lists: `artistId`, `artistName`, `releaseId`, `releaseTitle` and
  `releaseYear` appear on Track, recently played Track and playlist-entry
  responses, including MQL execution and dynamic playlist evaluation. The server
  fills them with one bounded query per page.
- The random Track mix can be filtered by favorites, an inclusive minimum rating
  (`mine` or consent-based `community`), a minimum community rating count, and
  caller dislikes of containing Releases or credited Artists. Community ratings
  include only active accounts that explicitly opted in; no identity or
  individual rating is exposed.
- Favorite Releases have their own listing at `GET /api/v1/favorites/releases`.
- The signed-in account's custom avatar is available at
  `GET /api/v1/profile/avatar`, with a private cache policy and `ETag`; the
  principal response reports its revision.
- Portable user-state exports include representative Release and Artist ids and
  years on favorite, rating and dislike Track references.
- Track artwork falls back to the representative containing Release cover when a
  Track has no own artwork.
- `/api/v1/capabilities` advertises `trackContext`, `mixFilters`,
  `communityRatings`, `favoritesReleases` and `accountAvatar`.

### Changed

- The native API contract advances additively from `1.9.0` to `1.10.0`; existing
  `/api/v1` operations, fields and clients are unchanged. No migration or
  configuration change is required.

## [1.9.0] - 2026-12-13

### Added

- WavPack (`.wv`) is now accepted source audio and converted to the stored MP3
  profile like FLAC, WAV and DSF (ADR-0076). A release delivered only as WavPack
  is discovered by automatic ingestion instead of being skipped, and it counts as
  a lossless source for preferred-audio comparison.
- AAC, AIFF/AIFF-C, ALAC, APE, DSDIFF (`.dff`), M4B, MKA, OGA and WMA are now
  accepted source audio beside the existing formats and converted to the stored
  MP3 320 kbps CBR / 48 kHz profile (ADR-0077). Existing MP3s are preserved.
  DFF/DST joins DSF, multichannel sources are downmixed to stereo, WMA Voice is
  excluded as non-music content, and VOB/video containers are not accepted as
  audio. WavPack behavior is unchanged and was verified against ADR-0076.

### Changed

- A Track can now appear in a Release only once (ADR-0080). Duplicate placements
  from soundtracks, discography drops and folded editions no longer inflate the
  tracklist; the duplicate decision picks the better audio instead of storing the
  same song twice.
- Audiobooks and radio plays are excluded from the catalog (ADR-0079). The M4B
  container is no longer accepted, and releases identified as spoken word by
  title or genre tag are skipped instead of being catalogued; the source files are
  left in place, and long-form music such as DJ mixes and ambient albums is
  unaffected.
- Undecodable, unsupported or terminally unreadable source tracks (and zero-byte
  files) are now deleted during ingestion instead of appearing as unfixable
  review cases; each removal is audited (ADR-0078). Damaged embedded cover art no
  longer marks a decodable track as invalid.

### Fixed

- The drop janitor now scans the same drop directory as the volume's
  automatic-ingest watcher instead of assuming `incoming` (ADR-0081, correcting
  the ADR-0067 implementation). On an installation whose watcher uses `complete`,
  every janitor cycle previously audited
  `dropDirectory=incoming skipped=drop-missing` and classified nothing. An
  existing janitor schedule pinned to a missing directory is repointed once to
  the watcher's directory with an `ingest.janitor.repoint` audit row; a configured
  directory that exists is never overwritten. `melodee admin drop-janitor` omits
  `--drop-directory` by default so the API resolves the watcher drop.
- The Admin UI header now renders a custom account avatar inside the 36px
  account-menu control instead of at the image's full intrinsic resolution. A
  full-resolution photo previously expanded to hundreds of pixels and covered
  part of the page.
- DSF (DSD) releases no longer fail ingestion with `media.output_invalid`. The
  conversion was already correct, but the duration check rejected it because the
  DSD decoder filter and MP3 encoder padding move the reported duration by about a
  second. DSD sources now use a wider duration window (ADR-0076).
- ALAC and APE now record `verified_lossless` source lineage, and uncompressed
  AIFF/PCM and WMA Lossless classify as lossless. Previously a repeated ALAC or
  APE import could look like an upgrade because the stored MP3's lineage said
  otherwise (ADR-0077).
- Long-form M4B/MKA audiobooks and large DSD converts no longer always hit the
  fixed five-minute normalization bound. Decode and normalize timeouts now scale
  with the probed duration under hard caps (ADR-0077).

## [1.8.0] - 2026-12-13

### Added

- The Admin UI header now shows the signed-in account's custom avatar from the
  existing account-avatar route, with accessible initials as the fallback. The
  header never breaks when the avatar is missing or unreadable (ADR-0049).
- The review queue now shows a queue-wide breakdown by reason code and open-case
  total, independent of the current page and page filter (ADR-0016 additive
  response fields). The queue supports multi-select and a confirmed **Delete
  selected** action that removes the queue items, deletes a linked canonical
  Track through the ADR-0048 cascade and reports any Release whose persisted
  observation now makes it incomplete (ADR-0072, accepted 2026-12-12).
- Artists can now be merged from the Artist page (ADR-0074). The dialog searches
  for the target Artist and maps every source Release to a target Release or a
  plain Artist move, with title/year suggestions. Same-title/same-position Tracks
  are consolidated by preferred-audio quality and the loser retired; different
  titles at the same position are appended as additions after the highest
  occupied position on that disc. All credits, aliases, external IDs, artwork,
  listener state and relationships move with target precedence, the source
  Artist and absorbed Releases are hard-deleted without a redirect, the source
  Artist name remains searchable as a historical alias on the target, and a
  saved mapping report is available under Library → Artist merges.
- Reports now include **Releases without artwork** and **Artists without an
  artist image**, both paginated and CSV-capable, using the current primary
  artwork role so the report agrees with what clients are served (ADR-0054,
  ADR-0066).
- **System → Doctor** shows bounded checks for database connectivity and pool,
  migrations, clock skew, per-volume storage reachability, jobs, a live SMTP
  handshake, provider circuits, compatibility credentials and configuration
  warnings. **System → Configuration** shows the effective environment values
  with every secret redacted. Configuration remains environment-only and a
  change requires a restart (ADR-0073, accepted 2026-12-12).
- Administrator accounts now receive an in-app warning notification by default.
  Security-relevant authentication events (replay, revocation, recovery,
  identity link/unlink, contact retirement and non-success outcomes) and
  capability/session changes reach the inbox; the header bell shows the unread
  count (ADR-0073, accepted 2026-12-12).
- The Jellyfin-compatible surface now answers `/Users/Public` and `/System/Info`,
  accepts the `MediaBrowser` authorization header, and records now-playing
  presence without requiring a verified duration (ADR-0071, accepted 2026-12-12).
- Administrators can now re-issue a one-time enrollment invitation for an
  account that was provisioned but never enrolled a sign-in method, keeping the
  same account, display name, imported listener state and capability grants.
  The account-detail screen offers **Send sign-in invitation** when the server
  reports no verified contact and no passkey; issuing supersedes any pending or
  lost token and returns the replacement token once. An account that already
  holds a verified contact, passkey or linked identity is refused with a
  conflict, so an invitation can never become an administrative way into an
  enrolled account (ADR-0070).
- The Admin UI now provides a full Track metadata editor (ADR-0069). Editors can
  change Track title, sort title, comment and BPM; the selected Release
  membership's disc, position, display title and addition flag; and the
  Release-wide album title, original year and main Artist under optimistic
  revisions and editorial locks. Saving can write the resulting ID3-style tags
  to the preferred media file through a verified stream copy; the API publishes
  a new immutable media asset revision, makes it preferred and retains the
  previous asset. A tag-write failure is reported separately and is retryable.
- DSF (Direct Stream Digital) sources are now accepted release audio and
  converted like FLAC and WAV: discovery, the automatic-ingest watcher and the
  drop janitor recognize `.dsf`, the existing verified probe/decode path
  normalizes it to the MP3 320 kbps/48 kHz profile, and DSD is classified as
  verified lossless for preferred-audio comparison (ADR-0068).
- Automatic ingestion now writes a hidden, signature-bound processing receipt
  into each directory it fully processes, and a bounded per-volume drop janitor
  reclaims verified processed residue, empty directories and sidecars through
  the existing `.consumed` mechanism (ADR-0067). Report-only is the default and
  deletes nothing; enforce mode is owner-gated after the dry-run report is
  reviewed. `melodee admin drop-janitor` triggers a run and prints the report.

- `scripts/ops/close_stale_source_reviews.py` closes open `source.incomplete`
  review cases whose source directory no longer exists under the inbound root.
  It is a dry-run by default; `--apply` writes the same audited `rejected`
  closure as queue deletion, with one `operations_audit` row per closed case,
  one transaction per batch, and a re-run-safe, idempotent result. Quarantined
  trees are counted separately and never treated as ingestable sources.

### Changed

- "Unknown duration" on Tracks and the catalog report now states exactly what it
  measures: live Tracks whose preferred asset has no verified duration. A new
  "no preferred asset" count makes Tracks outside that population visible
  instead of silently reporting a reassuring zero.
- Now Playing is now populated for native clients from authenticated stream
  activity, tolerates common OpenSubsonic `submission` spellings and form-encoded
  POST bodies, and shows a Track without a verified duration for the grace
  window instead of hiding the session (ADR-0071, accepted 2026-12-12).

### Fixed

- The Admin UI header is now labelled correctly for assistive technology. The
  notification bell's accessible name contains the visible unread count, and the
  account-menu trigger's accessible name contains the visible avatar initials, so
  the controls satisfy WCAG 2.1 AA "Label in Name" (2.5.3).
- A stopped Jellyfin session now clears presence even when the Track has no
  verified duration, and the Now Playing duration is labelled unavailable rather
  than rendered as `0:00`.
- Ingestion now recognizes a release year reported only under raw ID3 frame keys
  (`TYER`, `TYE`, `TDRC` and the original-release variants), and uses the release
  directory's `[YYYY]` prefix as a last-resort fallback when no CUE, NFO or
  embedded-tag year exists. A fully tagged drop whose only missing field was the
  year no longer opens a `source.incomplete` review. The fallback is applied only
  after stronger evidence and never overrides or contradicts it. This affects
  future ingestion only; existing open review cases stay open until resolved
  separately.

## [1.7.0] - 2026-12-11

### Added

- Ingestion now attaches artist imagery from legacy drop layouts (ADR-0066):
  numbered band photographs (`Band 01.jpg` beside the album directories) and
  `artist.jpg` become the artist's cover during automatic ingestion — the
  first verifiable photograph is the artist's primary image and the rest join
  the gallery — so discography drops no longer leave artists without artwork.
  A schema migration lets the gallery accumulate while keeping a single
  current primary per artist.

### Changed

- Automatic ingestion scans are fair and bounded (ADR-0055): each scan emits
  the candidates it finds within its budget and continues on the next cycle,
  so a growing drop no longer meets an all-or-nothing scan ceiling.

### Fixed

- Multi-disc releases now pick up their release-root cover during ingestion
  (ADR-0065): `cover.jpg` beside a release's disc directories becomes the
  release artwork instead of leaving the Admin UI with a not-found placeholder.
  The automatic search is bounded to the release root's direct children, keeps
  the existing image verification, and never replaces owner-set artwork.
- Auto-ingest no longer leaves artwork-only residue in the inbound drop: a
  fully ingested multi-disc release now leaves the drop entirely, including its
  release root with cover art and downloader metadata (ADR-0064). Cleanup is
  bounded to directories whose usable files were all ingested; other utilities
  sharing the drop directory are unaffected.

## [1.6.0] - 2026-12-10

### Fixed

- Ingestion duplication detection no longer loops on lossless re-imports: quality
  comparison is lineage-aware and compares normalized lossless audio at the
  storage-policy target profile (ADR-0056, migration 0093).
- ADR-0056 `merge`/`replace` outcomes now account for reused Tracks, so
  auto-ingest consumes a completed drop instead of leaving it in `incoming/`.
  Preferred-audio swaps are fenced and record MQS and fingerprint evidence;
  quarantine failures are surfaced instead of being reported as successful; and
  concurrent end-of-release additions serialize on the membership position.
- Exact-byte re-imports reuse the existing asset and report `TrackAction::Reused`
  without republishing or re-running fingerprint capture.

### Added

- ADR-0059: a same-slot higher-quality re-ingest upgrades `preferred_asset_id`
  through the fenced, audited ADR-0056 quality path. Ties and lower-quality
  arrivals keep the incumbent, and an active editorial asset lock suppresses
  automatic upgrades.
- ADR-0060: verified pre-normalization source digests are recorded against the
  committed asset (migration 0094), so identical non-MP3 re-imports skip decode
  and FFmpeg normalization while still requiring semantic identity.
- ADR-0061: Track identity folds conservative remaster/reissue/bonus suffixes in
  `(...)`, `[...]` and `- ...` forms (migration 0095) while keeping live,
  acoustic, remix, demo, instrumental, edit and numbered-part variants distinct.
- ADR-0062: release identity folds bracketed and dash-separated edition
  suffixes (migration 0096); a decorated later-year reissue folds forward onto
  the original; and a decorated first-ingested release stores the clean studio
  display title with an audit record.
- ADR-0063: factual Artist-to-Artist relationships (`artist_relationship` and
  `artist_relationship_evidence`, migration 0097) model associations between
  independently retained canonical Artists (`member_of`, `founder_of`,
  `leader_of`, `contributor_to`, `collaborates_with`, `side_project_of`,
  `backing_band_of`, `successor_of`) with full partial-date `NULLS NOT DISTINCT`
  uniqueness, calendar-date validation, and explicit verification provenance.
- Deterministic, bounded 1-hop relationship-aware Artist search across Native
  `/api/v1/search`, OpenSubsonic `search3`, and Jellyfin `MusicArtist` search,
  including an explicit allowlist of canonical-identity alias scopes.
- Additive `/api/v1` Artist Relationship endpoints (`GET /api/v1/artists/{artist_id}/relationships`,
  `GET/POST /api/v1/admin/artists/{artist_id}/relationships`,
  `PATCH/DELETE /api/v1/admin/artist-relationships/{relationship_id}`) with
  Admin UI management on the Artist detail page and an authenticated Admin-API
  bulk-import tool (`scripts/ops/import-artist-relationships.py`).
- Phase 1 duplicate Artist operational tooling (`scripts/ops/detect-duplicate-artists.py`,
  `scripts/ops/merge-duplicate-artists.py`, shared `scripts/ops/artist_dedup_lib.py`)
  with read-only `REPEATABLE READ` diagnostics, separate canonical display-name
  recommendations, entity-distinction/transitive-merge guards, approval-bound
  SHA-256 merge execution, and separate compound-credit reporting.

### Changed

- ADR-0059 amends ADR-0018 and ADR-0056, and ADR-0062 amends ADR-0058; ADR-0060
  and ADR-0061 refine the existing ingestion and identity records. All four were
  accepted by the owner on 2026-12-09.
- ADR-0063 refines ADR-0007 and was accepted by the owner on 2026-12-10.
  Additive `MINOR` `/api/v1` relationship endpoints are published and re-vendored
  across `admin-ui`, `auth-ui`, `cli`, and `website` (222 paths, 275 operations,
  114 administrative operations, 331 schemas).

When the product version is bumped, move these entries under a new
`## [<version>] - <date>` heading in the same change.

## [1.5.2] - 2026-12-10

### Fixed

- Duplicate release rows for edition variants no longer accumulate: release
  identity matches on an edition-stripped canonical title key (ADR-0058,
  migration 0092), so remaster/deluxe/year/catalog-number variants of the
  same album resolve to the canonical release. Folds are audited; performance
  markers are never folded; year, artist and kind guards are binding. The
  operator script `scripts/ops/fold-duplicate-releases.sh` folds existing
  duplicate groups (dry-run by default). No API wire change.

## [1.5.1] - 2026-12-09

### Fixed

- Corrected the Auth UI contract-baseline metadata to the 1.5.0/1.5.1 artifact
  and updated the integration suite's reviewed-contract digest.
- Updated the CLI lockfile to remove the yanked `serde 1.0.229` pin.
- Corrected the stale ingest test that still expected ADR-0052 review behavior;
  the test now asserts the ADR-0056 auto-resolution and idempotent re-ingest.
- No API surface change; this is a patch release metadata/test correction.

## [1.5.0] - 2026-12-09

### Added

- An administrative **Now Playing** view (`GET /api/v1/admin/now-playing`,
  `admin_reports`) shows Tracks likely playing across accounts and devices. It
  is inferred from OpenSubsonic/Jellyfin start/stop notifications and verified
  Track duration, never from stream requests, and it does not create a play.
  `getNowPlaying` now returns the caller's own active sessions instead of an
  empty list. The migration adds bounded operational presence only; listening
  history remains authoritative.
- A self-or-administrator **account profile** (`GET /api/v1/profile` and
  `GET /api/v1/admin/accounts/{account_id}/profile`) shows account details,
  all-time favorite/rating/dislike/pin and played counts, a 30-day listening
  statistics window, recent qualified plays, active sessions, compatibility
  devices and now-playing presence. The self view is interactive-only; the
  administrator view requires `admin_accounts`. The Admin UI exposes it at
  `/settings/profile` and `/access/accounts/{account_id}/profile` (ADR-0057).

## [1.4.9] - 2026-12-08

- Auto-resolution of membership variant conflicts (ADR-0056): identity-first
  routing replaces, merges, or quarantines conflicting variants instead of
  opening human reviews; every decision is audited.

## [1.4.8] - 2026-12-08

- Fair bounded auto-ingest scans (ADR-0055): reaching a scan budget
  (1,000 candidates per scan, entry bound) now truncates the scan and
  continues on the next scan instead of failing it, so drop trees larger
  than one scan's budget keep ingesting instead of stalling entirely.

## [1.4.7] - 2026-12-08

- The auto-ingest drop scan bound now covers the full migrated drop tree
  (4,000,000 entries): the 200,000-entry ceiling failed every scan with
  `job.scan.limit` once the migration dropped the whole library, stalling
  ingestion while the tree grew.

## [1.4.6] - 2026-12-07

- Legacy multi-image artwork ingestion (ADR-0054): the artwork table gains a
  `role` (primary/additional); automatic ingestion stores additional legacy
  artist photographs and release images without replacing primary artwork,
  deduplicated by content digest; the admin artwork list exposes the role.

## [1.4.5] - 2026-12-07

- Ingestion attaches a conventional `artist.jpg` from a release tree as the
  resolved release's main-artist artwork when that artist has no current
  artwork (owner-directed 2026-12-07); best-effort, audited like automatic
  cover attachment and never fatal to audio ingestion.

## [1.4.4] - 2026-12-07

- Release completeness is a persisted observation and a Reports view
  (ADR-0053): ingestion records the observed track count per source linked to
  the resolved release, and the Admin UI Reports section lists releases short
  of their observed source with CSV export.

## [1.4.3] - 2026-12-07

- Membership slot variant conflicts enter the review queue (ADR-0052):
  an ingest observation whose `(release, disc, position)` slot is held by a
  different canonical Track opens `ingest.membership_variant_conflict` before
  publication instead of hard-failing the job; a resolved case subsumes the
  observation and keeps the incumbent membership authoritative.

## [1.4.2] - 2026-12-07

- Auto-ingest enqueues a drop directory only after two consecutive scans observe
  an unchanged content signature (ADR-0051); in-flight copies are no longer
  ingested mid-copy. Migration 0088.

## [1.4.1] - 2026-12-07

Bug-fix candidate. Not published or production-qualified until the release
process (publish, pins, qualification, owner approval) completes.

### Fixed

- Ingest runs that committed valid track effects while also opening review
  cases terminated with `store.database` after the catalog commit: the
  `ingestion_effect` terminal-outcome check rejected the truthful
  `review_required` disposition, so the job and every retry failed, leaving
  committed releases and unconsumed drop entries (observed during the
  old-library migration). Migration 0087 widens the check.
- Retries that encounter an effect already owned by a prior attempt now
  complete idempotently instead of failing permanently.

## [1.4.0] - 2026-12-06

Candidate product version, not published or production-qualified. API contract
`1.4.0`; full API detail is in [`api/CHANGELOG.md`](api/CHANGELOG.md).

### Added

- **Administrative catalog deletion.** Administrators and catalog editors can
  permanently delete an Artist (optionally with all of its Releases), a Release
  (optionally with its exclusive Tracks) or a Track. Deletion is transactional,
  audited and reference-aware; the reserved Various Artists identity is
  protected and Tracks shared with another Release are detached, not deleted
  (ADR-0048).
- **Account profile editing and custom avatars.** Administrators can change an
  account display name and upload, read or remove a custom JPEG/PNG avatar. The
  avatar uses the existing storage-backed artwork pipeline with account-scoped,
  authenticated routes (ADR-0049).
- **A real server uptime value.** `GET /healthz` reports a stable
  `startedAtMillis`; the Admin UI derives uptime from it on `/admin/` and
  `/admin/system/status` instead of showing "Not reported".
- **Inbound video policy.** Automatic ingestion ignores a watched directory that
  contains videos but no music, and deletes video files from directories that
  also contain music. The behavior is controlled by
  `MELODEE_AUTO_INGEST_DELETE_VIDEOS`, default `true` (ADR-0050).

### Changed

- **Admin UI:** delete controls on Artist, Release and Track detail screens;
  Profile and Avatar panels on account detail; "Deliveries" is now
  "Notifications" on the Dashboard; the old "Served contract drift" panel is now
  a clearly labelled Contract consistency check comparing the Admin UI's
  vendored contract with the contract served by the API.
- **Contract:** OpenAPI advances to `1.4.0` with 215 paths, 266 operations,
  107 administrative operations and 308 schemas. Existing `/api/v1` operations
  are preserved; every consumer was re-vendored and every generated binding
  regenerated.
- **Configuration and operations:** the video policy is documented in
  `.env.example`, `compose.yaml`, `docs/configuration.md` and
  `docs/operations.md`.

### Fixed

- Removed the stale Admin UI/Auth UI contract-baseline metadata that made the
  version gates and the contract-drift panel report an old `1.3.0` contract.
- Kept the root contract/version/changelog declarations aligned with the
  authoritative artifact and component release metadata.

## Development history before 1.4.0

These feature passes landed in candidate versions `1.1.0`–`1.3.3` between
2026-12-02 and 2026-12-06. No product release was published for them; they are
retained as engineering history. Component-level release detail is in
[`api/CHANGELOG.md`](api/CHANGELOG.md).

| Candidate | Date | Scope |
|---|---|---|
| `1.3.3` | 2026-12-06 | Auto-ingest scan bounds raise; no contract-surface change |
| `1.3.2` | 2026-12-06 | Process-local job-concurrency knob |
| `1.3.1` | 2026-12-06 | Inbound root as a sibling of the volume mount |
| `1.3.0` | 2026-12-06 | Catalog-detail listener state, portable entity state, random tracks |
| `1.2.0` | 2026-12-05 | Dynamic playlist definitions, evaluations and interchange |
| `1.1.0` | 2026-12-02 | Independent-review remediation and request compatibility |

### First-class external PostgreSQL (2026-12-06)

Product-level deployment addition under ADR-0044. Bundled PostgreSQL remains the
default; no release, tag, image publication or production deployment is
authorized or implied.

- **Configuration.** `MELODEE_DATABASE_MODE` selects `bundled` (default when
  absent) or `external`. External mode requires separate
  `MELODEE_DB_ADMIN_URL` and `MELODEE_DB_APP_URL` PostgreSQL URLs, supports
  percent-encoded credentials, DNS/IP hosts, non-default ports, database names,
  `sslmode`/`sslrootcert` and a read-only `MELODEE_DB_TLS_CA_PATH`. Missing,
  invalid or conflicting configuration fails closed; URLs are redacted from
  diagnostics and never passed as process arguments.
- **Distribution.** `compose.yaml` remains the bundled topology.
  `compose.external.yaml` removes the bundled service and its health dependency,
  injects the external admin/runtime URLs and mounts the optional CA directory.
  External start/stop/install never create or start the bundled `postgres`
  service or its `postgres-data` volume.
- **API.** New read-only `melodee-api db preflight --role migration|runtime`
  validates actual server version, connectivity, role attributes, schema and
  migration permissions, `pg_trgm` availability and runtime DML grants with the
  configured credentials. `/readyz` bounds its database probe so a temporarily
  unavailable external server reports `503` instead of holding the request open;
  liveness stays independent.
- **Operator tooling.** `configure` accepts external mode and URLs noninteractively
  without overwriting an existing private `.env`. `preflight`, `pull`, `install`,
  `start`, `stop`, `status`, `bootstrap`, `ready`, `smoke`, `db-backup` and
  `db-credential-transition` are mode-aware. `install` applies the documented
  runtime grants inside the Melodee database only.
- **Recovery.** `recovery.py backup` dumps the configured external database with
  a one-shot, server-major-compatible client and captures the optional CA.
  `recovery.py restore` requires an explicit, empty, differently named target
  database supplied through environment variables, refuses an occupied or
  mismatched target, restores only that database and never creates or drops a
  database or role.
- **Compatibility.** External PostgreSQL 17 and 18 were exercised with disposable
  servers (fresh migrations, runtime preflight, readiness, restart, dump). The
  existing PostgreSQL 15+ API floor is retained; older servers are rejected.
- **Governance/docs.** ADR-0044, the ADR index, configuration, installation,
  operations, backup/restore, upgrade, architecture and component-contract
  documentation now describe both modes. Skills/tests: new distribution unit
  tests and `scripts/external_db_test.py` qualification harness.

### Entity-level Artist and Release listener state (2026-12-06)

Additive listener-state work under ADR-0039 through ADR-0042. No release, tag, image
publication or production import is authorized or implied.

- **API.** Heart and rate canonical Artists and Releases:
  `GET/PUT/DELETE /api/v1/artists/{artist_id}/favorite`,
  `PUT/DELETE /api/v1/artists/{artist_id}/rating`, and the equivalent Release
  routes. List hearted Artists with `GET /api/v1/favorites/artists`; list rated
  Artists, Releases and Tracks with `GET /api/v1/ratings/{artists,releases,tracks}`
  and inclusive `minRating`/`maxRating` filters. Existing Track favorite,
  rating, dislike and `GET /api/v1/favorites` behavior is unchanged.
- **MQL.** Adds `artist.preference.favorite`, `artist.preference.rating`,
  `release.preference.favorite` and `release.preference.rating` as Track-scoped
  fields. `preference.rating > 3` continues to query Track ratings; the new
  fields let a Track query follow its credited Artist and containing Release.
- **Database.** Migration 0083 adds typed `artist_favorite`, `artist_rating`,
  `release_favorite` and `release_rating` tables with account/entity primary keys
  and rating checks.
- **Catalog detail listener state.** `GET /api/v1/artists/{artist_id}`,
  `GET /api/v1/releases/{release_id}` and `GET /api/v1/tracks/{track_id}` embed
  the authenticated caller's `listenerState` (`favorite`, `rating`, `disliked`,
  `pinned`) using one shared, account-scoped read per request. The detail routes
  remain authenticated; anonymous callers receive `401 unauthenticated`.
- **Contract.** OpenAPI additively advances to 1.3.0 with 212 paths, 257
  operations and 304 schemas (one shared `ListenerState` schema); every consumer
  copy and generated binding is refreshed.
- **Tests/governance.** Disposable-database integration coverage for toggling,
  rating, lists, account isolation and MQL; ADR-0039 and ADR-0040 record the
  identity, persistence and query decisions.
- **Portable entity state (ADR-0041).** `melodee-user-state/1` now carries optional
  `artistFavorites`, `artistRatings`, `releaseFavorites` and `releaseRatings`
  arrays, with entity plan kinds and `entity_kind` unresolved references.
  Migration 0084 adds the target/resolution columns. The legacy exporter maps
  C# `UserArtists`/`UserAlbums` hearts and 1–5 ratings into the document. Empty
  sections are omitted so existing documents and digests are unchanged.
- **Entity dislikes and pins (ADR-0042).** Migration 0085 adds Artist/Release
  dislikes and Track/Artist/Release pins with preserved sort order. The API
  exposes dislike and pin PUT/DELETE routes and reports both in listener-state.
  `melodee-user-state/1` adds optional `artistDislikes`, `releaseDislikes`,
  `trackPins`, `artistPins` and `releasePins` arrays; the exporter maps C#
  `IsHated` and `UserPins` by PinType. Pins remain independent of favorites.

### Legacy listener-state import (2026-12-05)

Additive migration work. No release, tag, image publication, deployment or import
of real personal data into a shared environment is authorized or implied.

- **API.** `melodee-user-state/1` preview resolves a legacy reference by
  deterministic catalog evidence when no explicit mapping exists: a unique,
  non-retired Track with the same normalized title, a credited Artist with the
  same normalized name, and a media duration within two seconds. The match is
  recorded so later previews reuse it; ambiguous or incomplete evidence stays
  unresolved. The preview route now accepts an 8 MiB document. Preview and plan
  detail now return `stats`: total, added, already existed, conflicts, pending,
  unresolved items, distinct missing Tracks/Artists/Releases, and found/complete
  percentages. The portable Track reference gains an optional `release` hint.
- **Exporter.** `scripts/export_legacy_user_state.py --portable DIR` writes one
  `melodee-user-state/1` document per legacy account (with sharding above the
  API bound) containing Track likes, dislikes, 1–5 ratings, dated plays and play
  summaries, each with legacy reference and title/artist/duration hints.
  `--portable-only` skips the schema-1 NDJSON export.
- **Admin UI.** `/system/legacy/user-state` uploads a portable document, selects
  the target account, previews conflicts/unresolved references and applies the
  plan in bounded batches. A statistics panel reports added, already existed,
  conflicts, pending, missing Tracks/Artists/Releases and found/completed
  percentages. Re-running after catalog growth matches previously unresolved
  references; existing facts are skipped, never duplicated.
- **Docs/tests.** CLI migration and Admin UI administration docs describe the
  repeatable flow; API integration, exporter unit and Admin UI component tests
  cover evidence matching, sharding and preview/apply.

### Dynamic Playlist import follow-up

- Admin UI import now accepts legacy C# draft-wrapper JSON (the historical
  `*.json` files with `schemaVersion: 2`) as well as native
  `melodee-dynamic-playlist/1` documents. Legacy documents require an explicit
  source namespace/instance, prefilled for convenience, because the server must
  not infer historical source identity. Selecting the file and previewing no
  longer fails silently on missing source identity.
- Personal existing definitions can change their result policy through the
  revision-guarded compatibility update; the editor no longer treats it as
  read-only.

### Dynamic Playlist feature (2026-12-05)

Additive product work under accepted ADR-0005 and ADR-0020–ADR-0023. No release,
tag, image publication, deployment, production import or independent client
repository change is authorized or implied.

- **API.** Definition lifecycle/authority, bounded materialized evaluation
  sessions, consent-based community rating membership, validated MQL community
  field/registry metadata, strict legacy/native interchange, complete snapshot
  export, and additive contract 1.2.0 (197 paths, 228 operations, 278 schemas).
  Migrations 0079–0082; new required disposable-database suite
  `dynamic_playlists`; OpenSubsonic/Jellyfin reuse the shared evaluator.
- **Admin UI.** Authorized Dynamic Playlists Library screens: list (catalog,
  mine, shared), metadata detail with explicit preview and stable paging,
  revision-bound editor with MQL assistance and templates, import review/apply,
  definition/snapshot export, duplicate, lifecycle, artwork entry and
  current-account rating-sharing. Added component/unit and browser-fixture
  coverage; the API-backed browser acceptance spec remains conditional on a
  disposable stack.
- **CLI.** Definition create/edit/validate/preview/activate/deactivate/export/
  snapshot/import and current-account consent commands over the API, with the old
  static/concert behavior preserved.
- **Baseline repairs.** Auth UI release-metadata contract baseline and the CLI
  generated-operation assertion were reconciled to the authoritative contract
  without weakening contract authority.
- **Qualification.** Synthetic API/UI/CLI evidence is registered in the component
  gates. Real retained devices, the owner's corpus, production-scale performance
  and a real same-origin HTTPS API-backed browser run remain external.

### ADR governance migration (2026-12-05)

Documentation and governance change only; no application behavior, API contract,
stored data or deployment change. The owner instruction is recorded in
`design/evidence/adr-migration/OWNER-DECISION.md`.

- **Single flat repository.** All ADRs now live directly in the case-sensitive
  `design/ADR/` directory. The former `design/adr/` tree and its `api/`, `cli/`
  and `auth-ui/` subdirectories, plus their per-component indices, were removed.
- **Global numbering.** Root `ADR-0001`–`ADR-0005` are preserved. `ADR-0006`
  records the owner-directed flat-directory governance decision. Former
  component records are `ADR-0007`–`ADR-0037` in one deterministic sequence
  (`api`, then `cli`, then `auth-ui`; original component order within each).
  The durable old-to-new mapping is in
  `design/evidence/adr-migration/CROSSWALK.md` and `crosswalk.json`.
- **Normalization without invented history.** Every record follows
  `design/ADR/0000-template.md`. Decision substance and historical statuses were
  preserved; recorded dates and approval provenance were preserved where present.
  Unknown legacy metadata, including unrecorded proposal and acceptance dates, was
  recorded as null and tracked, not fabricated. 118 unverified approval fields
  across 26 records are tracked in
  `design/evidence/adr-migration/legacy-exceptions.json` with an owner resolution
  path. Unresolved proposals remain `Proposed`.
- **Complete index and references.** `design/ADR/README.md` is the single
  complete index and policy. Root and component `AGENTS.md`,
  `api/design/DECISIONS.md`, active design/user documentation, website generated
  component docs, the CLI gate script, `api/MANIFEST.sha256` and all active
  relative links were repointed. Historical evidence retains its original
  decision wording where links were not affected.
- **Automated enforcement.** `scripts/adr.py` validates canonical location and
  case, flat layout, identifiers, schema and sections, approval and lifecycle,
  legacy exceptions, relationships and reciprocity, relative links, the index and
  the root/component governance text; it can also check historical integrity
  against a Git baseline. Positive and negative tests are in `tests/test_adr.py`.
  The validator is integrated into `scripts/do-prechecks.py` and the distribution
  CI workflow. It establishes structure and consistency, not semantic
  correctness or the authenticity of claimed approvals; owner and independent
  review remain required.
- **Verification.** `python3 scripts/adr.py check` passes on the migrated tree;
  `python3 -m unittest tests.test_adr` passes; the root quality gate and
  distribution workflow include the check. No application behavior changed.

### post-migration ADR review (2026-12-05)

Governance/documentation change only; no application behavior changed.

- Accepted [ADR-0018](design/ADR/0018-ingestion-pipeline-as-built.md) and
  [ADR-0019](design/ADR/0019-mql-engine-as-built.md) as accurate as-built
  descriptions after verifying their cited source, tests and commits. Acceptance
  confirms the description, not inferred owner intent or production qualification.
- Recorded the review of all non-accepted ADRs in
  `design/evidence/adr-governance/POST-MIGRATION-APPROVALS.md`. Under the owner's
  follow-up instruction, ADR-0020–ADR-0023 were accepted on 2026-12-05 with their
  implementation conditions recorded.
- ADR-0002 was revised to the minimum deployable boundary and ADR-0005 was revised
  with API-first sequencing, UI acceptance, Playwright/accessibility/privacy gates
  and a feature-flag rollout condition. Both were accepted on 2026-12-05 after
  owner confirmation. No active `Proposed` records remain; ADR-0001 is `Superseded`
  history.

### outstanding data verification (2026-12-03)

Committed on `work/audit-remediation-102`; not merged, pushed, published or
production-qualified. This round closes the locally executable verification gaps
left by the preceding round.

- **Auth UI:** the passkey suite's last-usable-path precondition is isolated from
  contacts verified by earlier suites and restored exactly; the refusal assertion
  is scoped to the API alert. The six-suite real-stack run is a mandatory CI job
  and passes 6/6 twice consecutively (44.8 s, 44.3 s).
- **Workers:** an idle supervisor no longer refills a no-work slot while another
  attempt is busy. The defect committed 24,040 transactions in three seconds and
  pinned a CPU core; an idle API now uses 0.07%. Regression test added.
- **Storage:** finish reference-aware cleanup of retired generations left by an
  interrupted reclamation, and never unlink a content-addressed object that a
  same-volume move's new generation still references. Regression tests added.
- **Data qualification:** exact-byte reimport instrumentation with real
  `ffmpeg`/`ffprobe`/`fpcalc` child-process proof; ten composed filesystem and
  worker failure windows; composed export cancellation/disconnect accounting;
  the 40K/150K/550K synthetic scale matrix; and a 30-minute composed mixed-load
  endurance run. Evidence is under `design/evidence/`.
- **Verification:** API 35/35, Admin UI real-stack 17/17 plus scale 3/3, Auth UI
  6/6 twice, contracts/versions PASS, restricted database role verified.
- **Tooling:** `./scripts/dev` now loads the Compose project and loopback ports
  from the private `dev/dev.env` when they are not exported. Previously a plain
  `./scripts/dev status` used 8443/8025 and could probe an unrelated process
  instead of the configured 9443/9025 stack. Added regression tests for
  dev.env precedence and one-off environment overrides.

### independent-review closure and integrated acceptance (2026-12-02)

Committed on `work/audit-remediation-102`; not merged, pushed, published or
production-qualified. This round closes the third independent review's three
defects and reconciles the preceding corrective pass.

- **Contract:** add the advertised Admin UI `contract:generate:responses` and
  `contract:generate:matrix` scripts and a single root regeneration entry point
  (`make contracts-generate`) covering every consumer, including the website and
  the API administrative operation inventory. Regenerate every tracked artifact.
  Restore `Search.nextCursors` and the TrackDetail credits/memberships/revision
  required guarantees because the runtime always serializes them. The candidate
  contract remains OpenAPI 1.1.0, SHA-256
  `7ec27e49e48dc5babaff66cfb4d61e3a2675726fbde8a233b68afef28b3c3988`.
- **Real stack:** the four failing Admin UI browser scenarios are corrected; the
  contract-version check verifies agreement with the served artifact instead of a
  frozen literal. Real-stack browser and 500,000-Track scale suites are mandatory
  CI jobs and pass locally (17/17 and 3/3).
- **Database:** independent `MELODEE_DB_PASSWORD` and
  `MELODEE_APP_DB_PASSWORD`; the API runs as a restricted `melodee_app` role with
  no superuser, role/database creation, replication, bypass-RLS or schema
  ownership. Migrations, storage registration and bootstrap use the bootstrap
  credential in one-shot operator containers. An idempotent credential transition
  covers existing installations.
- **Gates:** Ruff and ShellCheck are mandatory in the root gate, generated
  consumer drift fails the root contract gate, and advisory retrieval retries
  only transient failures (three attempts maximum). The nine edge-routing tests
  pass in a disposable nginx/OpenSSL container.
- **Session:** a refresh that completes after logout/revocation/expiry is not
  recorded as a fresh rotation; Admin and Auth share the same protocol; a
  two-tab real-browser sign-out test passes.
- **Data:** canonical identity, worker fencing, storage and export suites pass;
  the explicit 550,000-row export completes in 38.4 s; the 7,500-request
  550,000-Track mixed workload completes with zero failed requests and statistics
  that match persisted state.
- **Verification:** API gate 35/35, Admin UI gate PASS, Auth UI gate PASS, CLI
  17/17, root distribution gate PASS, composed first run 40/40, backup/restore and
  baseline-to-candidate upgrade PASS. Independent re-acceptance and the external
  qualifications listed in `design/STATUS.md` remain outstanding.

### owner-testing blockers corrective pass (2026-12-02)

Targeted correction of the two material defects in the second independent
acceptance review (`kimi-followup-20261202T185857Z`, base `04a0956`). Committed on
the remediation branch and superseded by the round above; unpublished and **not**
merge- or release-ready.

- **DATA-02 / DATA-11 — canonical identity:** select the unique semantically
  compatible digest owner independently of unrelated owners; keep conflict review
  when no compatible owner exists; keep ambiguity only for multiple compatible
  owners. Preserves migration 0075, shared physical objects, independent listener
  state and reference-aware reclamation. A resolved conflict review can now be
  applied by re-running the originating succeeded ingest job, and retried jobs no
  longer collide with the previous attempt number. Third/subsequent, reversed,
  concurrent, approved-conflict and membership-idempotence regressions added. The
  reviewer's independent harness now passes.
- **DATA-08 / KF-02 — worker safety:** a reusable attempt fence locks and verifies
  the job row inside every protected commit transaction (catalog/membership,
  quarantine + audit, move switch, committed effect, quality/genre/fingerprint/
  milestones, progress, audit, reports, import batches, normalize output). Lease
  renewal runs in a dedicated bounded task; it can no longer wait on a handler-held
  job row while the handler cannot resume. Same-claim terminal completion is
  distinguished from a real retry. Grace-window success, cancellation, timeout,
  lease loss, recovery and bounded shutdown are preserved. The reviewer's stale
  `MoveHandler` reproduction now leaves the asset available with zero audit rows;
  the deterministic lock interleaving and the formerly stuck production ingest
  test complete normally.
- **KF-03 — dependencies:** replace yanked `sha2 0.11.2` with `0.11.3` and
  `pin-project-lite 0.2.18` with `0.2.19`; advisory checking remains enabled.
- **Verification:** full API gate **PASS 35/35** (0 failed/skipped/warnings);
  ingest suite 36/36; database suite 86 passed/1 skipped; both independent adverse
  harnesses pass; composed disposable first run 40/40; composed owner-testing
  rehearsal 79/79 including conflict review, approved distinct Tracks sharing
  bytes, subsequent equivalent reimports, favourites, streaming, cancellation/
  retry and restart persistence.
- **Still outstanding:** independent re-acceptance, SEC-07 recovery, PROD-07/
  NEW-02 contract compatibility, DATA-25 large import, DATA-27/28 real-media and
  endurance evidence, DATA-17 NAS profiles, PROD-13/14/19 publication and
  off-host recovery, live providers/WebAuthn/AT, ARM64 and SEC-03 owner decision.
  See `design/evidence/owner-testing-blockers/REMAINING-LIMITATIONS.md`.

### independent-audit corrective pass (branch `work/audit-remediation-102`)

> Superseded for the two owner-testing areas by the corrective pass above. The
> follow-up independent review found that this pass's "API gate 35/35" claim was
> not reproducible (two yanked dependencies) and that DATA-02/DATA-08 remained
> incorrect.

- Correct the 39 actions reopened by the Gemini 4 Neon and Kimi K3.1 Pro
  acceptance reviews plus seven additional findings. Still uncommitted and
  unpublished.
- Security/storage: descriptor-relative no-follow access for every media,
  artwork, passkey and probe read; platform-correct `O_NOFOLLOW`; hardened
  inbound parent traversal; private artwork no longer follows a bare active
  share; cookie refresh requires CSRF.
- Data: physical bytes separated from canonical Track identity; conflicting
  exact bytes enter review; reviewed distinct Tracks can share verified bytes with
  independent listener state; reclamation/moves are reference-aware; exact-byte
  membership commits are fenced and grace-window success is preserved.
- Authentication: atomic one-time credential finalization across recovery,
  device, magic link, passkey and invitation; retired contacts excluded from all
  path/count/notification/bootstrap decisions; serialized last-usable-path
  invariant.
- Authorization: capability gates before body extraction; OpenAPI-derived
  behavioral admin matrix; interactive-only account/storage/diagnostics
  administration; scope-intersected principal capabilities; recent-auth matrix
  for destructive operations; complete native listener/MQL scope classification.
- Abuse/runtime: anonymous admission on all auth endpoints with trusted-proxy
  CIDRs; atomic device attempt budgets; single-flight JWKS with cooldown; SSE
  fresh-EventSource reconnect and terminal handling; refresh-lease renewal.
- Contract/operations: API contract 1.1.0 with restored legacy requests and
  documented search/session surface; unified provenance hashing; HSTS preserved
  on every production route; request-id correlation in API logs; production debug
  prints removed; single mail telemetry; test credentials compiled out of release
  artifacts.
- Streaming export: whole-state export now streams the unchanged JSON envelope
  from a repeatable-read snapshot with per-row serialization, bounded memory,
  backpressure, two-request admission and cancellation/disconnect cleanup. 200K
  and 550K-row store tests pass; 40K/150K/550K probes complete 0/7,500 failures
  with 30/30 exports and <=25 MB API RSS. Large import plans remain capped at
  20,000 items (separate import-scaling limitation).
- Verification: API gate 35/35, Admin UI gate PASS, Auth UI gate PASS, CLI 17/17,
  root tests 47/47, real-nginx edge 9/9, live `systemd-creds` 2/2, full 45-check
  live CLI matrix against a clean export and real disposable API, packaged CLI
  container against a real API, local backup/restore PASS. Real-media/NAS, 24-hour endurance, live providers,
  published multi-arch clean-host install and off-host restore remain
  unqualified; see `design/evidence/independent-audit-remediation/`.

### independent-review remediation (branch `work/audit-remediation-102`)

- Address the consolidated 102-action audit (35 SEC, 29 DATA, 38 PROD; 138
  retained constituent records) on a dedicated branch. Nothing is merged,
  pushed, tagged, published or deployed.
- Authentication/authorization: purpose-bound one-time tokens, least-privilege
  automation delegation, independent authentication freshness, truthful session
  inventory, atomic last-administrator protection, anonymous admission budgets,
  device approval binding, JWKS caching, private artwork authorization, contact
  retirement, operator mail diagnostics, and a real-stack qualification of every
  supported sign-in method.
- Canonical domain: merge/split preserves all listener state, exact-byte reuse is
  separated from semantic Track identity, canonical editing honours editorial
  locks and revisions, and ingestion/job workers gain real scheduling, bounded
  concurrency, cancellation/fencing, subprocess containment and truthful
  attempt/effect reporting.
- Product: account invitation provisioning, canonical metadata editing, cold
  Artist/Track/Release detail, full-catalog filtering/sorting, search
  continuation, asset/merge/artwork inspection, share management and recipient
  playback, accessibility fixes, and real-browser boundary journeys.
- Operations: digest-pinned build inputs and provenance, hardened containers and
  edge headers, dependency advisory gates, first-run/storage setup, verified
  backup and restore into a fresh project, schema-aware upgrade/recovery,
  migration-lock measurements and reconciled runbooks.
- Performance: random selection 550K p95 9,984 ms → 148 ms; search p95 309 ms →
  1.9 ms; ingestion report repeat reads 2.4 s → 33 ms, with chart, export,
  authentication-overhead and sustained-mix measurements.
- Remaining limits are recorded honestly in the private execution register:
  published immutable images, off-host restore, production-topology/NAS
  qualification, prior-candidate upgrade, physical authenticators/live identity
  providers, accessibility AT session, and GitHub private vulnerability
  reporting (currently disabled at the repository level).

### Website publication preparation

- Preserve the original C#/.NET `melodee-net` documentation as a reviewed static
  archive under `/legacy/`, with a 128-decision URL inventory, 62 HTML redirects,
  copied historical assets, 7 documented exceptions and per-file provenance.
- Import 41 user-facing component documentation pages from six exact component
  revisions with source/output hashes and a manifest-derived sidebar; exclude
  internal design/evidence material.
- Import the pinned OpenAPI 1.0.1 artifact and publish a rendered 183-operation
  reference generated from it.
- Add official favicon variants, social metadata checks, local/preview/canonical
  build qualification, canonical sitemap/robots checks and legacy archive browser
  coverage. Document component compatibility gaps instead of asserting support.
- The GitHub Actions website workflow passed all 18 prechecks and deployed the
  noindex project preview at `https://melodee-project.github.io/melodee/`;
  read-only live verification passed. No component image, distribution release,
  canonical DNS record, custom domain or legacy Pages setting was changed. The
  separate distribution-prechecks workflow exposed an nginx test-harness
  permission bug; the harness is fixed and validated as a non-root Ubuntu 24.04
  user, and awaits a new CI run.

## [1.0.0] - 2026-12-01

- Consolidate the API, Admin UI, Auth UI and CLI sources into this repository
  under `api/`, `admin-ui/`, `auth-ui/` and `cli/`; reset Git history to one
  initial commit and tag `v1.0.0` as an engineering baseline only.
- Preserve component versions and wire behaviour: API `1.0.1`, Admin UI and Auth
  UI `2026.11.0-rc.0`, CLI `2026.11.0-rc.1`. Root `VERSION` is `1.0.0`.
- Make `api/openapi/v1/openapi.json` the single authoritative contract artifact;
  add `scripts/contracts.py` to re-vendor and drift-check the byte-identical
  consumer copies, and `scripts/versions.py` for product/component consistency.
- Build the development stack from repository-local component directories with a
  configurable project namespace, image prefix and ports; no sibling checkout.
- Replace the per-repository CI with root workflows (distribution, api, admin-ui,
  auth-ui, cli, website, release verification) and consolidate Dependabot.
- Namespace release tags: product `v<SemVer>`, components
  `<component>-v<version>`; a product tag verifies the baseline and publishes
  nothing.
- Import website component documentation and the OpenAPI artifact from this
  repository with content digests instead of external commits.
- Root `make check` / `make check-ci` run distribution checks and every component
  gate. The independent-review remediation backlog remains open.
- Website: add the reviewed `websocket-driver@0.8.3` override so newly published
  advisories in the `sockjs`/`webpack-dev-server` chain no longer fail the
  mandatory audit gate; document it in `website/DEPENDENCY-SECURITY.md` with a
  real WebSocket handshake regression test.

## 0.1.0-dev.1 — distribution hardening

- Split lifecycle diagnostics from the qualification gate: `status`, `stop`,
  `smoke` and `db-backup` no longer require a qualified lock, pins, TLS files or
  readable storage.
- Add `install --resume`, label-based project resource detection and a warning
  when another Compose project owns a Melodee database volume.
- Add reproducible static checks (Markdown links, real `nginx -t` for both
  templates) and a real-nginx edge routing test with synthetic upstreams.
- Harden the edge: streaming-only buffering include, vendored Auth UI security
  headers, provisional 16 MiB `/api/` request bound, gzip, `init: true`, a
  `curl`/`wget` API healthcheck fallback and a least-privilege `schema-check`.
- Add safety, lock, drift, install, stop and route-table tests; add ruff and
  shellcheck configuration and a Python 3.11/3.13 CI matrix with nginx.
- Add licensing scope notice, logo in the README, graphics provenance notes and
  refreshed status/evidence records. No image was published or qualified.
- Website: remediate all npm advisories to zero with three documented transitive
  overrides, commit the Playwright browser gate, add `npm run prechecks`
  (audit, licensing, secrets, lock integrity, builds, links, browser/visual),
  harden the Pages workflow and add Dependabot grouping.

## 0.1.0-dev.0 — initial development starter

- Establish the official multi-component Melodee distribution repository.
- Add pinned-image lock scaffold, Compose topology, candidate TLS routing and
  bundled CLI launcher, private local configuration, installation/schema guard,
  database-only backup and smoke helpers.
- Add operator documentation, design records, release gates and starter checks.
- No container images published or system deployment qualified. See status.
