# S4 listener-state readiness assessment

**Status:** NOT ELIGIBLE. S4 work is not authorized or implemented in this goal.

## Already available

- Canonical Track favorites keyed by canonical Track identity, with idempotent
  toggle and per-account listing.
- Listening events with qualifying-source policy and idempotency.
- Canonical/Virtual Release identity preserved through shared Tracks.
- Search, browse/detail and stable Track IDs.
- Legacy Track field inventory and no-write preview/reconcile for historical
  metadata.
- Correction export/import for aliases, decisions, locks and merge evidence.

## Required before S4 authorization

1. S3 exit: independent security review, real browser/device auth, supported
   client/platform matrix and long-duration playback refresh decision.
2. Listener-state import contract: namespaced legacy IDs, per-field conflict
   policy, newer-unlike/rating handling, summary/event overlap, pending resolution
   and idempotent retry. `ImportState` must remain disabled until this is approved.
3. Playlist persistence and occurrence identity: ordered entries, repeats,
   sections, concert imports and export/import idempotency.
4. MQL grammar/registry/validation and MQL-backed Dynamic Playlists.
5. Listening-history migration and reporting validation against real historical
   data.
6. Privacy/authorization model for personal and cross-user state.

## Exact blockers

| Capability | Blocker |
|---|---|
| ImportState | S4 contract + approved listener-state eligibility |
| Playlist migration | playlist schema/entry identity + import contract |
| Listening-history migration | overlap/unresolved-chronology policy |
| MQL/dynamic playlists | typed MQL implementation and privacy model |
| Concert playlists | ordered-entry import/export and performer resolution |
| Cross-client state | real client integration and S3 exit |

No S4 endpoint, table or job was enabled by this assessment.
