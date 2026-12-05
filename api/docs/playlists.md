# Playlists

Three kinds share one backend:

| Kind | Storage | Read behaviour |
|---|---|---|
| `static` | Ordered entry occurrences | Returns stored entries |
| `concert` | Ordered occurrences + concert metadata | Returns stored entries and concert facts |
| `dynamic` | Saved `mql/1` query | Evaluates the query at read time; no stored entries |

An **entry is an occurrence, not a Track**. The same canonical Track may appear at
several positions intentionally (encore, reprise, multiple performers). Entry ids
are stable occurrence ids and are never Track ids.

## Mutations and revisions

Every mutation carries the current playlist `revision`. A stale revision returns
`409 revision_conflict`; re-read and retry. Successful mutations increment the
revision and return it.

| Operation | Notes |
|---|---|
| `POST /playlists` | `kind` is `static`, `dynamic` or `concert`; dynamic requires `mqlQuery` |
| `PUT /playlists/{id}` | Title, description, visibility, MQL and explicit `resultPolicy` (dynamic only), concert metadata; omitted fields keep their value |
| `DELETE /playlists/{id}?revision=` | Retires the playlist (history is retained) |
| `POST /playlists/{id}/entries` | Append, or insert at `position` (later entries shift) |
| `PUT /playlists/{id}/entries/{entryId}` | Move to a position; optionally replace section/note |
| `DELETE /playlists/{id}/entries/{entryId}?revision=` | Remove the occurrence and close the gap |
| `PUT /playlists/{id}/order` | Full reorder naming every occurrence exactly once |

Entries accept optional `section` (≤100 chars) and `note` (≤200 chars), which model
concert opening acts, encores and guest appearances.

## Import and export

`POST /playlists/import` has three explicit modes:

* `create` — new playlist; `playlist` metadata required;
* `append` — add entries to an existing playlist at `revision`;
* `replace` — replace all entries at `revision`.

An `idempotencyKey` makes the call replay-safe: an identical retry returns the
original revision with `replayed: true`; reusing the key with a different document
is `400`. Import is atomic — partial entry writes never occur.

`GET /playlists/{id}/export?revision=` returns a `melodee-playlist/1` snapshot with
the revision, metadata and occurrence ids. A stale revision is `409`. Snapshots are
not persisted as separate rows; the exported document is the point-in-time record.

## Visibility and ownership

`private` (default) is owner-only. `public` playlists are readable by any
authenticated account but mutable only by the owner. Unauthenticated access is not
supported, and there is no anonymous share link (public sharing is a separate S5
feature).

## Unavailable Tracks

Entries whose preferred asset is missing, unavailable or quarantined remain in the
playlist with `available: false`. A playlist never silently drops an occurrence.

## Merge and split

Canonical Track merge moves playlist occurrences to the survivor while preserving
occurrence ids and order. Split restores the original Track. Listener-visible
playlist membership therefore survives reconciliation.

## Artwork

Playlist covers use the existing revisioned artwork pipeline
(`POST /api/v1/admin/artworks/playlist/{id}`, capability `admin_catalog`); the
playlist DTO exposes `artworkUrl` when a cover exists. Owner-facing upload is not
yet exposed; the Admin UI is the current artwork owner.

## Verification

`tests/api_v1.rs::playlists_support_entries_revisions_modes_import_export_and_merge`
covers creation, append/insert/repeat, sections/notes, moves, full reorder,
revision conflicts, removal gaps, export and stale export, idempotent replace with
conflicting-key rejection, create import (concert metadata), public visibility and
foreign-account denial, unavailable Track marking, cover upload, merge/split
occurrence preservation and retirement.


## Dynamic playlist definitions, lifecycle and evaluation

The definition is the saved `mql/1` predicate, an immutable management scope
(`personal` or `catalog`), visibility, active state and an explicit
`resultPolicy` (`order` plus `maxTracks` 1–1,000). A definition never stores a
manual membership list. Existing definitions keep a null policy and the legacy
title-ordered detail path until an explicit revisioned upgrade.

| Route | Purpose |
|---|---|
| `GET/POST /api/v1/playlists/definitions` | Personal definitions; `view=mine\|shared`, cursor filters |
| `GET /api/v1/playlists/{id}/metadata` | Metadata and server permissions; never evaluates MQL |
| `PUT /api/v1/playlists/{id}/active` | Explicit personal active state with revision |
| `GET /api/v1/playlists/{id}/definition` | Portable `melodee-dynamic-playlist/1` export |
| `POST /api/v1/playlists/preview` | Unsaved personal draft evaluation |
| `POST /api/v1/playlists/{id}/evaluations` | Begin a bounded saved evaluation |
| `GET/DELETE /api/v1/playlist-evaluations/{id}` | Ordered page; cancel caller-owned session |
| `GET /api/v1/playlist-evaluations/{id}/snapshot` | Complete ordered static snapshot |
| `POST /api/v1/playlists/definition-imports/preview` | Review a personal import plan |
| `POST /api/v1/playlists/definition-imports/{plan}/apply` | Apply with acknowledgements and idempotency |
| `GET/PUT /api/v1/listener/community-sharing` | Current-account rating-sharing consent |
| Admin `/api/v1/admin/dynamic-playlists…` | Catalog template list/create/read/update/active/retire/preview/export/import |

Evaluation sessions freeze membership and order for 15 minutes (never sliding),
cap the complete result at `maxTracks`, and expose paging through an opaque
base64url cursor bound to the session. Random order uses a server-owned seed and
is stable across pages; `Refresh`/`New shuffle` begins a new session. Pages
recheck ownership, source revision, active state, expiry, canonical correction
and the community privacy epoch. Private/no-store caching applies to every
evaluation and export response.

Admins can maintain any catalog template; catalog authority never exposes
another account's private personal definition. Personal public definitions
evaluate with the requesting listener's own favorites, ratings and history.

Community `community.has_rating` is true only when at least one active account
with explicit rating-sharing consent has a positive current rating. Consent is
false by default, current-account only and revision-guarded; withdrawal
invalidates older community-dependent sessions with
`409 evaluation_privacy_changed`.

Import preview is a review, not apply authorization. The native document schema
`melodee-dynamic-playlist/1` carries source namespace/instance/id, title,
description, kind, visibility, active state, `mql/1` and `resultPolicy`; it never
carries owner, scope, permissions or consent. Legacy C# SQL/draft conversion is
limited to the documented forms. Apply requires every required acknowledgement,
an `Idempotency-Key`, and a fresh actor/plan/expiry/revision check; the effect is
all-or-nothing.

