# User-state portability

Listener state can be exported from one Melodee installation and imported into
another account or installation. The portable schema is
`melodee-user-state/1`; import is two-phase and never silently overwrites local
facts.

## Export

`GET /api/v1/user-state/export` returns:

```json
{
  "document": {
    "schema": "melodee-user-state/1",
    "source": { "namespace": "melodee-native", "instance": "<opaque install hash>", "exportedAtMillis": "…" },
    "favorites": [ { "track": { "trackId": "…" }, "favoritedAtMillis": "…" } ],
    "ratings": [ { "track": { "trackId": "…" }, "rating": 5, "ratedAtMillis": "…" } ],
    "dislikes": [ … ],
    "history": { "events": [ … ], "summaries": [ … ] },
    "playlists": [ … ],
    "preferences": { "autoplayEnabled": true, "preferLossless": false, "scrobbleEnabled": true, "excludedGenres": [ … ] }
  },
  "digest": "<sha256 of the canonical document>"
}
```

The `instance` is a truncated hash of the installation's public base URL, not a
hostname, path or credential.

## Preview

`POST /api/v1/user-state/import/preview` accepts the document, optional explicit
`mappings` (`[{ "legacyRef": "…", "trackId": "…" }]`), an optional
`targetAccountId` (defaults to the caller; a different target requires
`admin_accounts`) and an optional `idempotencyKey`.

Preview never writes listener state. It validates the schema, version and bounds
and records one decision per item:

| Decision | Meaning |
|---|---|
| `apply` | The item will be applied at apply time |
| `skipped` | The local fact already exists (favorite/dislike) |
| `skip_newer` | A strictly newer local rating is kept |
| `conflict` | Local chronology is unknown, or a summary/playlist/preferences already exist; the local value is kept |
| `unresolved` | A legacy reference has no canonical mapping yet |

Conflicts and unresolved items are returned in the preview response. An identical
retry with the same `idempotencyKey` returns the same plan (`replayed: true`); a
different document under the same key is `400`.

## Apply

`POST /api/v1/user-state/imports/{id}/apply` requires the current
`planRevision` and applies at most `limit` items (1–1000, default 200) in ordinal
order. Each response returns the new revision and the remaining count; repeat with
the returned revision until `status: "applied"`. A stale revision is `409`.
`POST …/apply-job` queues the same work through the durable `ImportState` job,
which resumes from the cursor, reports progress and is cancellable.

Apply is idempotent: re-running a batch after a crash re-applies only facts that
are safe to re-apply. A disappeared local fact is not deleted.

## Conflict policy (conservative)

* favorite/dislike: added if absent; absence in the document never removes one;
* rating: replaced only when the imported instant is strictly newer; unknown
  chronology keeps the local value and reports a conflict;
* historical summary: inserted only when no summary exists for that source and
  Track; otherwise a conflict;
* playlist: create-only; an already-imported source playlist is a conflict and is
  never modified;
* preferences: applied only when the account has none.

## Dates and summaries

Dated listening events are imported as `unknown_coverage` evidence: they remain
traceable but never count as qualified plays. Historical cumulative summaries are
stored separately (`historical_play_summary`) and are never expanded into events or
added to event counts.

## Unresolved references

Legacy references without a mapping are recorded in a review queue. List them with
`GET /api/v1/user-state/unresolved`, then resolve with
`POST /api/v1/user-state/unresolved/{id}/resolve` and `{ "trackId": "…" }`. Later
previews reuse the resolution automatically.

## Limits

At most 20,000 items, 500 playlists and 9,999 entries per playlist per document;
strings and array sizes are bounded by the published schema. Plans are bounded and
can be listed through `GET /api/v1/user-state/imports`.

## What is not supported

* Applying a real private historical export: the operator must supply and run it
  explicitly; this API never reaches out for one.
* Deleting local facts because the document lacks them.
* Merging cumulative play counts into dated listening events.


## Dynamic definition fields

Personal user-state export/import carries optional dynamic `resultPolicy` and
`isActive` fields. Historical documents without them keep the legacy null-policy,
active defaults. Import always creates personal definitions: it never imports
catalog management scope, owner authority, permissions or community consent, and
never increases account authority. Imported cumulative play summaries remain
separate from qualified listening events used by `history.play_count`.
