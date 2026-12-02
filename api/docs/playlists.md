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
| `PUT /playlists/{id}` | Title, description, visibility, MQL (dynamic only), concert metadata |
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
