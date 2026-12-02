# C5 — listener state, MQL, playlists, portability and history

C5 is implemented against the pinned native API **1.0.0** and exercised by
disposable integration tests. The CLI is an API client: MQL is validated and
executed only by the server, canonical identity is resolved only by the server,
and playlist entries are opaque occurrence ids. The CLI never opens PostgreSQL or
a Storage Volume.

## Implemented surface

| Area | Commands | Contract operations |
|---|---|---|
| MQL | `mql fields`, `validate`, `execute`, `preview` | `listMqlFields`, `validateMql`, `executeMql` |
| Playlists | `playlist list/show/create/update/delete`, `add-entry`, `move-entry`, `remove-entry`, `order`, `export/snapshot`, `import`, local `validate` | 12 published playlist operations |
| Listener facts | `listener state`, `rating set/clear`, `dislike set/clear` | `getTrackListenerState`, `set/clearTrackRating`, `set/clearTrackDislike` |
| Preferences/genres | `listener preferences show/set/exclude-genre/include-genre`, `listener genres`, `playback autoplay` | `get/setListenerPreferences`, `listGenres`, `autoplayCandidates` |
| History | `history list/recent/stats`, `playback report` | `listListeningHistory`, `listRecentlyPlayed`, `listeningStatistics`, `recordPlay` |
| Portability | `state export/inspect/preview/plans/plan/apply/apply-job/unresolved/resolve` | 10 published user-state operations |
| Sharing/notifications | `share list/create/revoke/view/stream`, `notification list/read/read-all/subscriptions/set-subscriptions/subscribe/unsubscribe` | 10 share/public + 6 notification operations |

## Safety properties

- **Server-owned MQL.** The CLI forwards query text and renders the registry,
  validation diagnostics (including UTF-8 byte offsets) and result pages. Local
  checks are limited to transport bounds and are never presented as validation.
- **Occurrences, not Tracks.** Playlist entry ids are stable occurrence ids and a
  Track may intentionally repeat. The CLI does not deduplicate or substitute.
  Every mutation carries the current revision; a stale write is surfaced as
  `revision_conflict` and not retried blindly.
- **Import idempotency.** Import requires `--mode create|append|replace` and
  `--idempotency-key`; `replace` requires `--yes`. The accepted portable format is
  the published `melodee-playlist/1` snapshot or import body; no invented format
  is accepted.
- **Independent listener facts.** Favorite, rating and dislike are separate
  commands and separate state; clearing one does not change another. Ratings are
  1–5. Genre exclusions and autoplay are server policy; the CLI only renders the
  policy response.
- **Preview never mutates.** `state preview` calls only the preview operation.
  `state inspect` is local-only, validates the published schema/bounds and
  recomputes the canonical SHA-256 exactly as the API exports it; a digest mismatch
  exits 4. `state apply` requires the current revision and `--yes`.
- **Conservative import.** The CLI reports server decisions (`apply`, `skipped`,
  `skip_newer`, `conflict`, `unresolved`), preserves unresolved legacy references,
  supports explicit mappings/account targets, and never deletes a local fact
  merely because the document omits it. Historical summaries are not expanded
  into dated plays.
- **Privacy/bounds.** History/statistics are derived from the credential account;
  there is no cross-account parameter. Ranges are epoch milliseconds with a
  server-bounded window, timezone affects only local-day buckets, limits/cursors
  are validated before the request and opaque cursors are preserved.
- **One-time secrets.** Share tokens are written only to a private `--out` file
  and read from a private `--token-file`; they are not printed.

## Interactive-session authorization boundary

The 1.0.0 transport permits automation credentials only on catalog, favorite,
playback-reporting and administrative routes. MQL, playlists, listener
preferences/ratings/dislikes, user state, history, statistics, shares,
notifications, account security, automation-token management and
compatibility-credential management require an **interactive session**. The CLI
implements the separately published native magic-link session
(`auth login --method magic-link`) with rotation, and surfaces
`INTERACTIVE_SESSION_REQUIRED` for an automation credential instead of retrying
or bypassing. This is an upstream authorization boundary, not a CLI gap.

## Automated verification

- `tests/c5_mock.rs`: 18 controlled-loopback tests covering paths, bodies,
  occurrence preservation, import modes/idempotency, revision conflicts, local
  query bounds, independent listener facts, preference read-modify-write,
  history/statistics filters, canonical user-state digest verification, preview
  non-mutation, apply confirmation, private share token handling, subscription
  replacement and account/admin inventory paths.
- Binary unit tests cover the typed client, credential families, token redaction
  and generated catalog/contract invariants.
- The disposable live suite logs in through a loopback SMTP magic link, then
  exercises MQL, static/dynamic/concert playlists, repeated occurrences,
  import/create/append/replace, rating/dislike/preferences/genres/autoplay,
  play reporting/history/statistics, synthetic state export/inspect/preview/apply,
  unresolved references, sharing, notifications, automation/compatibility
  credentials and session refresh/logout. Results are recorded in
  [C3-LIVE](C3-LIVE.md) and the sanitized report.

## Limits

- Real historical import remains HOLD (`S6-04`) and is never applied by this
  repository. All apply tests use synthetic fixtures.
- Cancelling a durable `apply-job` requires the account's `admin_jobs`
  capability; a listener account without it cannot cancel through the admin
  surface. The plan remains resumable.
- Real-scale playlist/import corpora and Android/MeloAmp consumers are external.
