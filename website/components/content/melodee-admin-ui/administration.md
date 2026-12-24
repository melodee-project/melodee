---
title: "Administration guide"
sidebar_label: "Administration"
slug: "/melodee-admin-ui/administration/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.13</code>. License MIT. Status: release candidate 2026.12.13; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

This guide describes the implemented administration surfaces and their safe
limits. The API remains authoritative for every permission, value and effect.

## Shell and navigation

- Header: brand, primary group tabs, global catalog search (`Ctrl+K` / `Cmd+K`),
  an unread in-app notification bell and the avatar/initials account menu.
- Sidebar: Overview, Library, Ingest / Jobs, Devices, Users & Access,
  API & Integrations, Storage, Reports and Settings. The Settings tab owns the
  System group (Status, Doctor, Configuration, Notifications, Legacy Migration,
  User State Import) plus My profile, Appearance and Notification Preferences.
  The active group expands its contextual links. Below 1000 px the sidebar becomes
  a labelled navigation drawer; below 600 px the header search becomes an icon
  button.
- Global search opens a dialog and navigates to `/search?q=…`. It is never the
  same control as a page-local filter. Local filters are labeled “current page”.
- Appearance: System (default), Light or Dark, plus Comfortable (default) or
  Compact table density. Preferences are applied before first paint where
  possible and persisted only as non-sensitive local preferences.
- Status text is mandatory. Unknown server states render neutrally with the
  actual value and an explanatory tooltip. `succeeded` is displayed as
  “Completed” with a tooltip that quotes the raw server state.

## Dashboard

The Overview dashboard reads live API reports and offers an explicit **Refresh**
action. A deployment can enable automatic refresh with the public build option
`VITE_DASHBOARD_REFRESH_SECONDS` (default `60`; `0` disables it). Automatic
refresh pauses while the document is hidden and never overlaps an in-flight
read; it never invents a value or retries a failed read on its own.

## Library

### Tracks

`/library/tracks` is a cursor-paged canonical Track list. The API accepts
`limit`, `cursor`, `q`, `artist`, `release`, `genre`, `year`, `sort` and
`direction`; filters apply to the whole catalog and reset the cursor. Selecting
a row reads its detail. Administrative deletion is a separate capability-gated
workflow.

`/library/tracks/:trackId` shows identity, Release memberships, preferred media,
storage assets, quality coverage and locks in tabbed sections. An editor can
preview the server-reported preferred asset with explicit play, seek, time and
mute controls. The preview never records a play, never changes preferred media
and never enables an asset the server reports as unplayable. Genres are replaced
only from the canonical genre registry. Preferred media is an explicit editorial
acceptance; existing media is not deleted. Merge, locks, artwork and quality are
separate guarded workflows.

The **Curation** tab provides the full Track metadata editor (ADR-0069). It edits
Track title, sort title, comment and BPM; the selected Release membership's disc
number, position, display title and accepted-addition flag; and the Release's
album title, original year and main Artist. Album, year and main Artist are
Release-wide, and the form states that changing them affects every Track on the
Release. Structured credits and canonical genres keep their dedicated panels.
The editor is revision-checked for both the Track and the Release; a stale
revision or an active field lock returns `409` and nothing is overwritten.

The **Media tags (ID3)** panel previews the deterministic tag projection
(title, sort title, artist, album artist, album, year, track/disc number, genre,
composer, comment and BPM). Saving metadata can write the projection to the
preferred media file automatically, and the panel can retry the write. The API
rewrites through a verified stream copy, publishes a new immutable media asset
revision, makes it preferred and retains the previous asset. A tag-write failure
does not roll back the saved catalog correction; the UI reports it separately and
offers a retry.

### Artists

`/library/artists` is cursor-paged and locally filterable. The API accepts
`limit`, `cursor`, `sort` (`artist` or `created`) and `direction`; the default
order is most recently created first, and the **Created** column shows each
record's creation time. Changing the sort or direction resets the cursor.
`/library/artists/:artistId`
loads the canonical Artist detail from the API (including releases, artwork,
field locks, alias creation, scoped match decisions, and factual Artist
Relationships per ADR-0063). The Overview places Releases in the main column as
a thumbnail grid with a Table alternative. A Release is marked missing artwork
only when the API reports `hasPrimaryArtwork: false`; the header summary, filter
and card state then distinguish it from releases whose cover is available.
Counts are page-local while more Release pages exist. Listener state is a compact
right-rail panel. The **Relationships** panel displays outgoing and
incoming relationships with human-readable directional labels (`Member of`,
`Has member`, `Former member of`, `Backing band for`, `Collaborates with`,
etc.), provenance evidence, search-to-add, and `Verify`, `Reject`, and `Remove`
actions. Removing a relationship deletes only the link and never modifies either
Artist's releases, artwork, metadata, or listener state.

**Merge artist** opens the ADR-0074 dialog. The admin searches for a distinct,
live target Artist, then maps every source Release either to a target Release or
to a plain move under the target Artist; suggestions use normalized title and
original year, and several source Releases may map to one target. The action
requires a reason of at least 3 characters and the exact typed phrase
`MERGE <first 8 characters of the source Artist id>`.

The merge is one-way. The target Release survives and keeps its title, year,
classification, main Artist and primary artwork; source primary artwork becomes
additional unless the target has no primary. Source memberships move, same-title/
same-position Tracks are resolved by preferred-audio quality (lossless before
lossy, then bitrate/sample rate/bit depth; a tie keeps the target Track) with the
loser merged and retired, and different-title position conflicts are appended as
additions after the highest position on that disc. All source credits, aliases,
external IDs, artwork, listener state and relationships move with the target
winning conflicts. The source Artist and absorbed source Releases are hard-deleted
with no redirect, so old ids return not found. The saved report at
`/library/artist-merges` is audit evidence of the mapping and counts; it is not a
restore point and the merge cannot be undone from the UI.

### Releases

`/library/releases` and `/library/releases/:releaseId` show canonical Release
metadata, ordered Track memberships and revisioned classification. The list is
server-sorted by Updated (default, newest first), Created, Main Artist, Release
or Original Year with an explicit direction; the **Created** and **Updated**
columns show the record timestamps, and changing the sort, direction or page size
resets the cursor. The page-local text filter applies only to loaded rows.
Original year is stable; codec belongs to assets. Classification is
revision-checked: a `409` requires a re-read, never an overwrite.

`/library/releases/virtual` is a bounded loaded-page filter (`kind = virtual`)
because no separate Virtual Release operation is published. It states the
coverage limit and offers pagination.

### Corrections

The review queue shows a queue-wide breakdown of open cases by reason code and
the total open count, independent of the current page and the page-only filter.
Selecting 1–100 rows enables **Delete selected**: the queue items are closed as
rejected with an audit entry, a review linked to a committed Track deletes that
Track through the catalog deletion cascade, and a Release whose persisted source
observation now exceeds its committed memberships is reported as incomplete.
Cases with no canonical Track are removed from the queue only and are labelled
"Not linked". This is a reviewed, bounded selection — never a blanket
"resolve all" — and the confirmation states the selected count and the Track
cascade.

- `/corrections/reviews` lists ingestion review cases. The list endpoint has no
  published filters, so filtering is current-page-only.
- `/corrections/reviews/:reviewId` shows immutable evidence, generic candidate
  arrays as returned, prior decisions and only the server-published available
  actions. Resolution requires a note and is never applied in bulk.
- `/corrections/locks/:kind/:id` supports only the committed field vocabulary:
  Track `title`, `track_artist_credits`, `sort_title`, `comment`, `bpm`; Release
  `title`, `original_year`, `main_artist`, `classification`; Artist
  `display_name`, `kind`. A Track asset lock is separate.
- `/corrections/merge?source=…` requires a verified distinct target, a reason and
  a typed phrase. The server returns the merge journal id and affected counts.
  There is no dry run or blind batch merge.
- `/corrections/merges` lists saved Track merge journals and shows the detail
  returned by `adminGetMerge`, including reference counts and dropped
  credits/locks. A split still requires a known journal id, a reason and a typed
  phrase; the page does not claim a restored catalog state.
- `/corrections/transfer` exports portable corrections and validates an imported
  document with the server dry run (`?dryRun=true`). **Apply** is bound to that
  exact reviewed dry-run result and performs one ordinary import; re-importing
  does not reverse it.

### Quality and artwork

- `/library/tracks/:trackId/quality` displays the returned assessment and
  deterministic reference calibration. Missing coverage is not zero. Per-Track
  reassessment of stale assessments is offered as a bounded batch: the operator
  chooses a maximum assessment count, the server reports scanned/reassessed/
  failed counts, and the page re-reads the assessment. No score is computed in
  the browser.
- `/library/artwork/:ownerKind/:ownerId` lists the owner's current, retired and
  additional artwork revisions with cursor pagination, and opens a selected
  revision's detail and derivatives. It accepts JPEG, PNG or WebP uploads up to
  the server-configured artwork maximum (default 50 MiB) or downloads a public
  HTTPS image URL. `/library/artwork/maintenance` prunes retired
  derivative revisions (keep 0–100 per owner, default 2) and enforces a derivative
  cache byte budget; the server reports removed/files-removed counts and the UI
  never claims success before that response.

## Ingest and jobs

- `/ingest/inbound` browses one bounded server-relative directory at a time and
  shows open-review feedback (`openReviewCount`/`directOpenReviewCount` badges
  per row and in the selected-directory summary, plus reason counts and missing
  fields) and the latest watcher scan (`rootAudioFilesIgnored` included).
  **Inspect diagnostics** and row badges open the read-only diagnostics dialog
  for the selected path: aggregated open review reasons with missing fields,
  affected review cases linked to `/corrections/reviews/:id`, the exact-path
  watcher/ingest state (`auto_ingest_album_state`) and the latest watcher scan
  job/audit. It calls
  `GET /api/v1/admin/storage/inbound/reviews` (requires both `admin_storage` and
  `admin_catalog`), refreshes the directory and diagnostics every 30 seconds
  while the page is open and visible. The dialog's operator actions call
  `POST /api/v1/admin/storage/inbound/actions`: **Retry now** enqueues ordinary
  ingest and refreshes watcher state, **Ignore / quarantine** marks a path skipped
  without deleting media, **Unignore / re-discover** clears scan state, and
  **Save metadata & retry** writes a bounded `melodee-metadata.json` override
  (title, artist, year, track mapping) and retries. Review resolve/reject still
  belongs to the catalog review pages and now re-arms the source automatically.
  Directory selection never enqueues ingestion; “Queue ingest from here” carries
  the volume and path to the form, not to the URL (ADR-0094).
- `/ingest/new` requires `volume`, `sourcePath`, `generation`, `currentYear`,
  `mainArtistKind` and `creditKind`. It returns a job id; it does not claim
  completion. No browser upload or filesystem access occurs.
- `/ingest/normalize` requires `volume`, `sourcePath` and `outputPath`. The media
  policy is server-owned; no arbitrary codec/bitrate option is offered.
- `/operations/jobs` uses server state/kind/active/schedule/volume filters and
  cursor pagination. Live progress opens only for the selected job, closes on
  change/unmount, reconnects with bounded backoff and falls back to a bounded GET
  poll. A cancellation request is not terminal until the server says so.
- `/operations/jobs/:jobId` shows the snapshot and eligible controls. Because
  `adminGetJob` does not return eligibility, eligibility is read from the
  selected inventory row or the first bounded inventory page; if absent, actions
  are disabled rather than guessed. `?action=cancel|retry` requires a reason.
- `/operations/job-controls` edits full per-kind controls with
  `expectedRevision`; a `409` re-reads the server values.
- `/operations/schedules` creates/edits/retires interval schedules. The update
  operation supports only `enabled` plus revision, so kind/interval/next run are
  read-only in edit mode. Retirement is a soft retire: future execution stops and
  occurrence/job/audit history is retained. Run-due is a global bounded action,
  not a per-schedule “run now”.

## Storage

- `/storage/volumes` lists name, kind, status, priority, minimum free and owner
  epoch. Mount paths are deliberately not displayed. Volumes are created and
  mounted out of band; there is no create/delete control.
- `/storage/volumes/:volumeId` changes status, priority and minimum free bytes
  using `expectedOwnerEpoch`. It cannot change the mount path. Status `locked`
  refuses new writes; `missing` means absent with no local fallback.
- `/storage/assets` uses the supported filters: volume, format, availability,
  integrity, preferred, quarantined, locked, track and a creation range. Relative
  paths are safe metadata; absolute paths are not shown.
- `/storage/assets/:assetId` reads the asset directly with `adminGetStorageAsset`
  and only falls back to the selected inventory row when a deep link cannot read
  it. Move queues a durable job to a distinct active volume and navigates to the
  returned job id; it never reports an optimistic move. Quarantine and
  release-quarantine are separate confirmations and availability is re-read, never
  assumed. No file delete or direct/synchronous move is exposed.

## Reports and snapshots

Catalog, storage, providers, jobs, quality, ingestion, completeness and the two
missing-artwork reports display exactly
the returned values, coverage, dictionary version and generation instant. CSV
export uses the documented `format=csv`; JSON export serializes the returned
document. Ingestion supports an explicit date range and IANA timezone, displays
the server’s returned `fromDay`/`toDay`/watermark and does not interpolate gaps.
The catalog report keeps `unknownDurationTracks` (preferred-asset duration
missing) separate from `tracksWithoutPreferredAsset` (no preferred asset at all);
neither is treated as zero and neither is inferred from the other.

**Releases without artwork** and **Artists without artwork** list owners with no
current primary artwork, include an "additional artwork only" flag, link to the
owner's artwork page, page by cursor and export CSV through the same report
mechanism. The reserved Various Artists system identity is excluded from the
artist report. Retired revisions and additional gallery imagery do not satisfy
the requirement. Ingest-time artwork attachment is described in ADR-0066; a
report row means the serving path would return the placeholder.

**Now Playing** is bounded operational presence, not a play history and not an
audit feed. A session is shown while an account/device's last reported position
plus the remaining verified Track duration plus the server `graceMillis` window
has not elapsed. A Track without a verified duration stays visible for the grace
window after its last observation. Paused and expired sessions are not returned;
the server never creates a `listening_event` from this operational presence.

A native client may also manage presence explicitly with `PUT`/`DELETE
/api/v1/playback/presence`: progress is bound to the current account/device
occurrence, a new playback id replaces the row, and a short-lived tombstone
ignores delayed operations for a replaced or cleared occurrence. An explicit
client sends `X-Melodee-Presence: explicit` on stream requests when it manages
presence itself. When listened milliseconds and a verified duration are known,
the page shows a scrobble-threshold badge computed from the current playback
policy; it reports the threshold as unavailable or not reported otherwise.
Completion, skip or stop clears the live session; the terminal
`POST /api/v1/plays` record remains the history fact with its completion state.
The page refreshes every 15 seconds only while the document is visible, and
account and device identity are shown only on this `admin_reports`-gated route.

Supported snapshot kinds are catalog, storage, quality, jobs and providers.
Ingestion snapshot capture is not offered. Snapshots are immutable point-in-time
objects; their generic payload is shown as bounded JSON. No delete/retention
editor exists.

## Users, access and credentials

- `/access/accounts` searches by display name (server `q`) and shows lifecycle
  metadata and capability grants. Responses omit contacts, token digests and
  protected paths.
- `/access/accounts/invite` provisions an account, lists pending/expired/
  consumed/cancelled invitations and can cancel or re-issue a pending one. It
  returns a one-time enrollment token exactly once. Leaving every capability
  unchecked creates an
  ordinary listener account (the MeloAmp case); grants are still applied
  server-side and the UI is not an authorization boundary. Account
  administration requires a recent interactive authentication. When the API
  answers `reauthentication_required`, the page hands off to the Auth UI
  `reauth` flow, preserves the non-secret draft and never resubmits
  automatically. The same step-up action is offered for account status, session
  revocation and capability changes.
- `/access/accounts/:accountId` grants/revokes the six registered capabilities,
  enables/disables the account, revokes all sessions and re-issues a sign-in
  invitation. **Send sign-in invitation** is offered only when the server reports
  an active account with no verified contact and no passkey; it keeps the same
  account, profile and grants, supersedes any pending or lost token and shows the
  replacement one-time token once. An account with a verified contact, passkey or
  linked identity is refused with a conflict — use the Auth UI recovery flow
  instead — and a disabled account must be enabled first. Self status changes and
  last-administrator revocation are rejected by the server. `admin_providers`
  now gates `/api/v1/admin/providers/*`, so the grants table and the Provider
  Circuits page agree.
- `/access/accounts/:accountId/profile` shows one account's profile: all-time
  listening counts and a bounded 30-day statistics panel. A platform
  administrator holding `admin_accounts` can edit the display name (1–200
  characters, unique among active accounts) and upload or remove a JPEG/PNG
  avatar up to the server-configured artwork maximum (default 50 MiB). The
  account owner can read its own profile through the
  self route; the panel never shows contact addresses, credential secrets or
  fabricated metrics.
- `/access/devices` manages only the caller’s sessions. The current session signs
  out through the documented logout; another session revokes by exact id. Device
  consent and pending approvals belong to the Auth UI.
- `/integrations/automation` issues scoped
  automation credentials with an explicit purpose, future expiry and the eight
  published scopes. The token is shown once and removed from history state. The
  account’s capabilities still bound what a token can do.
- `/integrations/credentials/:id` revokes one exact automation or compatibility
  credential. `/access/compatibility` manages per-device OpenSubsonic/Jellyfin
  credentials; the secret is shown once and never stored.
- `/integrations/providers` lists provider circuits and resets an exact host with
  a typed confirmation. It does not edit provider credentials or budgets.

## Notifications, legacy and system

- The header bell shows the caller's unread in-app count (capped at `99+`) and
  links to `/settings/notifications`. A failed inbox read leaves the shell usable
  and the next visible poll or window focus retries. The account menu shows the
  custom avatar when one can be read; otherwise it renders accessible display-name
  initials, so the header never depends on an avatar read.
- `/settings/notifications` edits channel subscriptions, minimum severity and the
  event allowlist, and marks the caller's in-app notifications read. The first
  administrator created by bootstrap receives an enabled `in_app` subscription at
  `warning` severity; migration `0102` gives the same default to existing active
  administrators holding any administrative capability. Every invited account,
  including a non-administrator invitee, receives the same warning-level in-app
  default. It is a default, not a policy lock: disabling it or raising the
  threshold is an explicit account choice.
- Security-relevant authentication events (refresh-token replay, revocation,
  recovery, identity link/unlink, contact retirement and non-success outcomes)
  and capability/session changes publish sanitized in-app notifications. A token,
  contact address or credential value is never included.
- `/system/notifications` monitors bounded delivery records and queues a test.
  Queued is not delivered. No arbitrary text send, per-delivery retry or channel
  secret editor is published.
- `/system/legacy` previews a legacy export and field dispositions; it performs no
  writes. `/system/legacy/reconcile` reports matched/ambiguous/unmatched rows and
  downloads the returned report client-side. No migration commit exists.
- `/system/legacy/user-state` imports a `melodee-user-state/1` document
  (requiring `admin_accounts`) into a selected account. Preview builds a
  digest-bound plan; apply runs bounded batches until the plan reports `applied`.
  The page lists conflicts and unresolved legacy references and never deletes a
  local fact. A statistics panel reports added, already existed, conflicts,
  pending, distinct missing Tracks/Artists/Releases, and the found/completed
  percentages. Re-running the preview after the catalog grows matches references
  that were unresolved before; already-present facts are reported as `skipped`.
- `/system/status` shows liveness, capability discovery, authentication methods,
  bounded metrics, uptime derived from the API-reported process start time, and a
  SHA-256 comparison of the served OpenAPI against the Admin UI's vendored
  contract. Liveness is not readiness. No restart, update, log tail, audit feed
  or backup control exists.
- `/system/doctor` (requires `admin_jobs`) runs bounded, read-only checks for
  database connectivity and pool, the migration ledger, clock skew, per-volume
  storage reachability, job backlog, a live SMTP handshake, provider circuits,
  compatibility credentials and configuration warnings. Each check reports
  `ok`, `warn`, `fail` or `not_configured` with a remediation. Doctor never
  restarts a service, retries a job or changes configuration.
- `/system/configuration` (requires `admin_jobs`) shows the effective environment
  configuration grouped into sections. Non-secret values are visible; a secret is
  shown only as configured or absent. Configuration is validated at startup, so a
  change requires a restart; there is no configuration write operation.

### Dynamic Playlists

`/library/playlists` is the authorized management surface for MQL-backed
definitions (requiring `admin_catalog`). The three tabs use different server
sources: **Catalog templates** reads the catalog management list, **My
playlists** reads the caller's personal definitions, and **Shared with me**
reads other accounts' active public personal definitions read-only. Search,
state, visibility, saved order and list sort are server filters; changing any
filter resets the cursor, and the page never evaluates a row to invent a count.

`/library/playlists/:playlistId` reads metadata without executing MQL. The
**Preview results** action starts one bounded evaluation for the current
account. Next/Previous reuse the same evaluation, and refresh is explicit:
random order is labeled **New shuffle**. Expiry, privacy or revision
invalidation is explained and requires a new evaluation. Snapshot export is a
separate static artifact download; it does not create a static playlist.

`/library/playlists/new` and `/library/playlists/:playlistId/edit` form the
revision-bound editor. New definitions default to private, inactive, random
order and 100 Tracks. Save requires successful validation of the current MQL
source; a lost create retries the same idempotency key, and a revision conflict
keeps the local draft for an explicit Reload or Reapply decision. Drafts never
leave component memory. Existing personal definitions can change their result
policy through the same revision-guarded compatibility update that carries the
other editable fields.

`/library/playlists/import` previews one JSON definition (maximum 256 KiB) with
server-owned conversion, acknowledgements and a replace-or-copy conflict
decision. Native `melodee-dynamic-playlist/1` documents carry their own source;
legacy C# JSON and the C# draft wrapper (for example a `users-starred-songs.json`
with `schemaVersion: 2`) require the operator to confirm the historical source
namespace and instance before preview. The source identity only reconciles
repeated imports; it never grants ownership, management scope or consent. A
detected static snapshot is directed to the documented CLI snapshot import rather
than being turned into a dynamic definition. The **My rating
sharing** dialog manages only the current account's opt-in community rating
existence; it is never enabled by an import.

## Guarded actions

| Action                                             | State     | Why                                                      |
| -------------------------------------------------- | --------- | -------------------------------------------------------- |
| Correction import apply                            | Supported | Bound to the exact reviewed server dry-run result        |
| Artwork prune / cache prune                        | Supported | Bounded keep-revisions/cache-budget request and response |
| Quality reassessment                               | Supported | Bounded batch; server reports scanned/reassessed/failed  |
| Any unsupported create/delete/mount/worker control | Absent    | No published operation                                   |
| Auth UI continuation to admin route                | Supported | Allowlisted same-origin `/admin/...` destinations only   |

See [`../design/evidence/implementation/contract-gaps.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/contract-gaps.md)
for operation/field/constraint evidence.
