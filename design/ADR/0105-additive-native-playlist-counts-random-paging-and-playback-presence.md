---
id: ADR-0105
title: "Additive native playlist counts, seeded random paging and explicit playback presence"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - api-contract
  - playlists
  - playback
  - presence
  - reporting
  - compatibility
summary: "Additive /api/v1 contracts let native clients opt in to bounded dynamic playlist counts, deterministic seeded Track pagination with bound cursors, and explicit account/device playback presence with listened time and stale-occurrence tombstones; presence remains operational and never creates a play."
date_recorded: "2026-12-22"
date_proposed: "2026-12-22"
date_accepted: "2026-12-22"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner-approved plan for the native Android client in the 2026-12-22 session, relayed through the delegating lead; server and Admin UI portions."
status_authority: "Project owner"
status_reference: "The same owner-approved plan for the native Android client in the 2026-12-22 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0038
  - ADR-0071
  - ADR-0082
related_adrs:
  - ADR-0016
  - ADR-0021
legacy_ids: []
qualification: "Accepted 2026-12-22 by owner-approved plan. Feature verification passed: final api_v1 plus dynamic_playlists (159 tests), API library (379 tests), Clippy and formatting, Admin UI gate (309 tests including NowPlayingPage), and Admin/Auth/CLI contract checks. Repository-level pre-existing gaps remain: one MusicBrainz admin inventory scope test, release-version docs pinned to the v1.17.0 tag digest, and the website npm-engine precheck. No version bump, tag, publication or independent live-stack/Android qualification is claimed."
---

# ADR 0105 — Additive native playlist counts, seeded random paging and explicit playback presence

## 1. Context and problem statement

The native Android client needs three server capabilities that do not exist on
the current 1.17.0 surface:

- Playlist list rows do not expose dynamic membership counts. The existing
  per-request bounded summary path serves compatibility protocol lists but not
  the native list.
- `GET /api/v1/tracks/random` is a one-shot uniformly random selection and has no
  seed or cursor. A client cannot page a stable shuffled sequence.
- Now Playing presence is inferred from stream activity and protocol start
  notifications (ADR-0071). A client that manages an audio occurrence itself
  cannot report reliable cumulative listened time or an occurrence identity, and
  stream inference may overlap with its own progress reports.

The existing decisions remain authoritative: a listing must not allocate a
persisted evaluation session merely to show counts (ADR-0021, ADR-0038);
listener state is account-scoped (ADR-0011); and `listening_event` written by
`POST /api/v1/plays` is the single terminal play fact. A presence update must
never create a play.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Additive `/api/v1` evolution only | [ADR-0016](0016-ecosystem-versioning.md) | No published field, route or default behavior is removed or redefined |
| No evaluation session for list counts | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md), [ADR-0038](0038-per-request-summary-deduplication.md) | Reuse the parameterized bounded summary query and add a has-more signal in the same query |
| Seeded paging must be stable and cursor-bound | Owner-approved plan | Order is a deterministic function of seed and catalog identity; the cursor is bound to account, seed and filters |
| Paging filters remain additive | [ADR-0082](0082-additive-client-context-mix-filters-and-self-avatar.md) | The new mode applies to the existing filter set; the no-seed mode is unchanged |
| Presence is operational, not history | [ADR-0071](0071-native-playback-presence.md) | New presence writes and clears never insert a `listening_event`; `POST /api/v1/plays` stays terminal |
| Client-managed occurrence identity and listened time | Owner-approved plan | `PUT` carries a UUID playback id and cumulative played milliseconds; a new occurrence replaces the current row |
| Delayed writes must not resurrect a finished occurrence | Owner-approved plan | Retain replaced/cleared ids as tombstones for a bounded interval and ignore stale writes |
| Admin operators need honest threshold visibility | Owner-approved plan | Admin Now Playing gains optional `playedMs` and policy/duration-based `scrobbleThresholdReached`; absent facts are omitted, not reported as false |
| Completion remains visible in history | Existing playback contract | Completed/skipped occurrences clear presence; only the terminal play record retains completion state |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add dynamic count fields to every native playlist row through evaluation sessions | Reuses the evaluation response shape | Creates durable session state for a read-only list and expands the operational footprint | Rejected |
| Compute has-more with a second offset query | Simple SQL change | Doubles bounded summary work and can disagree with the count under concurrent catalog changes | Rejected |
| Use offset pagination for seeded random | No keyset token needed | Results shift when eligibility changes, duplicates/skips are likely, and filters are not implicitly bound | Rejected |
| Use a sessionless, deterministic hash order with a keyset cursor | Stable sequence, no server session, cursor can bind account/seed/filters | Sorting eligible Tracks is more work than bounded raw sampling | Selected, explicitly opt-in |
| Keep inference-only presence | No new endpoint | Cannot report cumulative listened time, occurrence identity or threshold status reliably | Rejected |
| Infer presence only when streams are not explicit | Small server table change | An explicit client would still race stream-derived rows and late operations could overwrite newer state | Rejected; retain inference as the default and add an opt-out header |

## 4. Decision

1. **Capability discovery.** `GET /api/v1/capabilities` adds the boolean flags
   `playlistListCounts`, `seededRandomPaging` and `nativePlaybackPresence`.
2. **Opt-in playlist list counts.** `GET /api/v1/playlists` accepts
   `includeDynamicCounts=true`. Only policy-backed dynamic playlists contribute
   bounded summary targets; their rows gain optional `resultCount` and
   `hasMoreMatches` fields. Static, policy-less and unrequested rows omit both
   fields. The existing bounded summary query keeps the first `max_tracks` rows
   by order ordinal and uses the extra `max_tracks + 1` row to prove has-more in
   the same parameterized UNION ALL query, with no evaluation session.
3. **Seeded random pagination.** `GET /api/v1/tracks/random` accepts optional
   `seed` and `cursor`. Seeded mode orders the eligible set by
   `md5(seed || public_id), public_id`, returns the existing `nextCursor` when
   more matches exist, and binds continuation to the requesting account, seed and
   normalized filters. The no-seed mode remains the existing one-shot random
   selection with no cursor.
4. **Explicit native presence.**
   - `PUT /api/v1/playback/presence` accepts the JSON body
     `{trackId, playbackId, positionMs, playedMs, state}`. `playbackId` is a
     client-generated UUID for one Track occurrence; `playedMs` is cumulative
     and required. `state` is `playing` or `paused`.
   - `DELETE /api/v1/playback/presence` takes query parameters `trackId` and
     `playbackId` and clears only the matching current occurrence.
   - Both operations return `204` for applied and ignored stale/mismatched
     operations. Progress for the current occurrence keeps the greatest reported
     `playedMs`. A different `playbackId` replaces the row. Replaced or cleared
     ids are tombstoned for ten minutes; a delayed PUT/DELETE for a tombstoned
     occurrence is ignored. Existing completion/skip/stop clear paths also
     tombstone the current occurrence.
5. **Stream inference opt-out.** A native stream request carrying
   `X-Melodee-Presence: explicit` skips stream-derived presence. Without the
   header, stream inference remains unchanged.
6. **Admin Now Playing projection.** `GET /api/v1/admin/now-playing` optionally
   adds `playedMs` and `scrobbleThresholdReached`. Threshold status is computed
   from the server's current playback policy and the verified preferred-asset
   duration. `playedMs` is omitted for inferred rows; threshold status is omitted
   when listened time is unavailable or the duration is unknown. Completed and
   skipped occurrences do not remain visible: completion clears presence and the
   terminal `POST /api/v1/plays` record remains the history fact. The Admin UI
   renders the threshold badge/status when known and labels unavailable facts
   without inventing a value.
7. **Presence is never a play.** Neither presence operation nor stream inference
   creates a `listening_event`. `POST /api/v1/plays` remains the single terminal
   play fact.
8. **Contract versioning.** The API version stays `1.17.0` in the Unreleased
   tree; no release version, tag or publication is implied by this decision.

## 5. Rationale

The bounded summary path already solves the expensive part of dynamic playlist
counts. Extending it with an ordinal is a small, set-based way to retain exactly
the capped rows while proving continuation, preserving ADR-0038's deduplication
and deadline without introducing sessions. For random paging, a deterministic
hash order plus a bound keyset token gives the client a reproducible sequence
without server-side page state; keeping the no-seed path untouched avoids a
compatibility regression. Explicit presence lets the client own occurrence
identity and listened time, while tombstones close the race where a delayed
progress write would resurrect a completed occurrence. Omitting unknown
threshold facts keeps the Admin view honest.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0105-C01 | Native playlist count fields MUST be opt-in, bounded, sessionless and omitted when unavailable or not requested. | V01 |
| ADR-0105-C02 | Seeded random paging MUST be deterministic for a seed and MUST reject a cursor whose account, seed or filter binding differs; the no-seed mode MUST remain one-shot. | V02 |
| ADR-0105-C03 | Presence writes, clears and stream inference MUST NOT create a `listening_event`; `POST /api/v1/plays` remains the terminal play fact. | V03 |
| ADR-0105-C04 | Presence MUST apply only to the current account/device occurrence; replaced or cleared occurrences MUST be tombstoned and delayed operations for them MUST be ignored. | V03 |
| ADR-0105-C05 | Admin threshold status MUST use the current server policy and verified duration, and MUST be omitted when those facts are unavailable. | V04 |
| ADR-0105-C06 | All wire additions MUST be additive `/api/v1` changes with capability discovery; existing clients and the no-seed random mode MUST remain compatible. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- Native playlist lists can show bounded counts and more-matches state without
  durable evaluation sessions.
- Android clients can page a reproducible shuffled sequence with a token bound
  to the current account and filter set.
- Clients can report occurrence progress and cumulative listened time, and the
  Admin page can show an honest threshold status. Finished occurrences are
  cleared and cannot be resurrected by delayed writes.

### Negative consequences and risks

- Seeded random mode must sort eligible Tracks and is intentionally opt-in;
  the existing no-seed mode remains bounded raw sampling.
- Tombstones are extra bounded operational state and are pruned by the retention
  cleanup job. A tombstone older than ten minutes no longer blocks a late write.
- Presence updates serialize per account/device to make occurrence replacement
  deterministic; this is low-volume operational traffic.

### Compatibility and product behavior

All route, capability, query and response additions are additive under
`/api/v1`. The no-seed random operation, stream presence inference without the
opt-out header, and existing playlist list responses are unchanged. The OpenAPI
`PageTrack.nextCursor` description is corrected from UUID to an opaque
endpoint-specific string because seeded continuations cannot be UUIDs. Existing
page clients treat cursors as opaque strings. No release version bump is part of
this decision.

## 8. Security, privacy and data integrity

- Presence remains scoped to the authenticated account and stable device key;
  no cross-account read or write is introduced.
- Presence operations require the listener write scope for automation
  credentials and the existing account authority for interactive sessions.
- Cursors contain an opaque fingerprint and keyset position, not internal numeric
  ids; reuse with another account, seed or filter set is rejected.
- Tombstones store only account/device/occurrence identity and an expiry, are
  not play facts and are deleted by retention. No secrets, tokens, filenames or
  binary data are added.
- Playlist count summaries use the existing bounded statement deadline and
  never persist results. Seeded random cursor content is parsed with
  size/version checks.

## 9. Performance, memory and operational implications

Playlist counts reuse one bounded UNION ALL summary query per request, carry a
3-second SQL deadline, group identical definitions and add no per-row query.
The has-more proof adds no second execution; the extra capped row is inside the
same branch. Presence reads remain bounded by `MAX_LIST`; tombstones add a small
indexed table and are pruned by the retention job. Seeded random pagination sorts
eligible Tracks and is therefore explicitly opt-in and more expensive than the
existing sample-based unseeded mode. The storage and expected operational costs
of tombstones are bounded by the ten-minute expiry.

## 10. Implementation, migration and recovery

- Migration `0120_playback_presence_occurrence.sql` adds nullable
  `playback_presence.playback_id` and `playback_presence.played_ms`, a paired
  nullability/nonnegative check, and the indexed
  `playback_presence_tombstone` table.
- `api/src/store/now_playing.rs` owns occurrence replacement, cumulative
  played-time updates, tombstones and cleanup; the native stream handler honors
  the opt-out header.
- `api/src/http/api/playback_presence.rs` exposes the PUT/DELETE contract;
  route classification uses `listener.write` for scoped automation credentials.
- Playlist summary changes are bounded and additive; seeded random pagination
  is implemented in the listener store with an HTTP-layer cursor fingerprint.
- Rollback at the application level can stop using the new routes and header;
  the migration is additive and does not rewrite existing presence rows.
  Existing inferred rows have `playback_id` and `played_ms` as `NULL`.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0105-C01 | API playlist list count tests plus bounded summary assertions | Capped count/has-more values; omission for static/policy-less; zero evaluation sessions | Passed — final api_v1 144/144; `playlist_list_dynamic_counts...`; `dynamic_playlists` 15/15 |
| V02 | ADR-0105-C02 | API seeded random determinism, continuation, account/seed/filter binding and invalid-seed tests | Stable sequence; no duplicates/skips; mismatched or unseeded continuation rejected | Passed — final api_v1 `seeded_random_tracks...` |
| V03 | ADR-0105-C03, C04 | API presence lifecycle, stale occurrence, completion and stream opt-out tests | Applied/ignored 204s; tombstone protection; completion clears; no `listening_event` from presence | Passed — final api_v1 presence tests and existing compatibility Now Playing test |
| V04 | ADR-0105-C05 | Admin Now Playing DTO/schema checks plus Admin UI threshold test | `playedMs`/threshold presence and omission rules; UI labels match | Passed — Admin UI gate 309 tests (including NowPlayingPage), typecheck and build |
| V05 | ADR-0105-C06 | `make contracts-check`, API/Admin UI gates and route/contract tests | No contract drift; route classification passes; existing no-seed/API tests pass | Partial — OpenAPI, Admin/Auth/CLI consumer checks, route/mount and new-operation tests pass; full `contract_api` is 7/8 due the pre-existing MusicBrainz admin-inventory scope mismatch |
| V06 | ADR-0105-C01, C03 | Root/API prechecks and migration application under the disposable database harness | Migration applies, tests pass, no publication or version bump | Partial — 159 database tests, 379 unit tests, Clippy, formatting and migration checks pass; the repository-level release-version and website npm-engine prechecks remain blocked as noted below |

Feature-specific verification passed. Three repository-level gaps were observed
and are outside this ADR's implementation: at `HEAD` the OpenAPI artifact digest
was already `1a89fb9a…` while the release-baseline documents still pinned the
v1.17.0 tag digest `62b9fa6e…`; the MusicBrainz administrative inventory already
classified `GET /api/v1/admin/musicbrainz/status` differently from the runtime
scope table; and this environment's npm 12.2.3 does not satisfy the website
`engines.npm >=10 <12` precheck. The version, tag and release-baseline documents
were intentionally not changed while the contract version remains 1.17.0.
Android client tests and live-stack/vehicle qualification are outside this
repository and are not claimed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0038](0038-per-request-summary-deduplication.md) | Extends bounded summary rows with has-more detection in the same query while preserving per-request deduplication |
| Refines | [ADR-0071](0071-native-playback-presence.md) | Adds the explicit native presence follow-up and the per-stream inference opt-out while retaining inference as the default |
| Refines | [ADR-0082](0082-additive-client-context-mix-filters-and-self-avatar.md) | Adds new capabilities and seeded extensions to the existing filter set additively |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive `/api/v1` evolution; no version bump in this change |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | No evaluation session for list counts |
| Requirement | [ADR-0071 §14](0071-native-playback-presence.md) | Records the future explicit presence operation that this decision implements |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-22 | Proposed | Coding agent | Additive native client contract plan for playlist counts, seeded random paging and explicit presence |
| 2026-12-22 | Accepted | Project owner | Owner-approved plan for the native Android client in the 2026-12-22 session, relayed by the delegating lead; server and Admin UI scope |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The server and Admin UI portions are
implemented and feature-tested in the working tree; the unrelated
repository-level verification gaps are recorded in §11. Android client
implementation and its qualification remain a separate repository deliverable.
The seeded random mode intentionally trades bounded sampling for a deterministic
sort. Tombstone expiry is ten minutes, so a delayed occurrence operation older
than that is outside the protection window. No release, version bump, tag,
publication or independent live-stack qualification is authorized by this
record.
