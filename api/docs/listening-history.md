# Listening history and statistics

History is built only from qualified listening events. Native clients submit the
explicit play contract (`POST /api/v1/plays`); OpenSubsonic completed scrobbles
and Jellyfin stopped sessions submit through the same central qualification
policy. A stream request, Now Playing presence report, cache fill or prefetch
never creates a play, and duplicate delivery of the same client event id is one
play.

## Now Playing is not history

Operational presence is separate from this history:

* an authenticated native stream request refreshes presence without a play;
* OpenSubsonic `scrobble` with `submission=false`/`0`/`no` (case-insensitive) and
  Jellyfin `POST /Sessions/Playing` record presence only;
* a Track with no verified duration (`0`) remains "likely playing" for the
  two-minute grace window after the last observation, but that grants it no
  history row;
* a compatibility stop without a positive position and a verified positive
  duration clears presence without recording a listening event.

See [listener state](listener-state.md#now-playing-presence) for the full model.

## Endpoints

| Operation | Purpose |
|---|---|
| `GET /api/v1/history?fromMillis=&toMillis=&limit=&cursor=` | Personal qualified plays, newest first |
| `GET /api/v1/history/recent?limit=` | Distinct recently played Tracks with counts |
| `GET /api/v1/stats/listening?fromMillis=&toMillis=&timezone=&limit=` | Totals, local-day buckets, top Track/Artist/Release charts |

The window defaults to the last 30 days and may not exceed 366 days. `limit` is
1–100 (history/recent default 25, charts default 10). Ranges use epoch
milliseconds with an exclusive end.

## Qualification

A play counts only when the server-side, versioned policy qualifies it (reported
duration and fraction of the verified asset duration). `not_qualified` and
`unknown_coverage` events are stored as evidence but never reported as plays.
Changing the policy revision does not rewrite past qualifications.

## Timezones

`timezone` is an IANA name (for example `America/Chicago`) validated against
PostgreSQL's timezone database. It affects only the local-day buckets; range
boundaries remain absolute instants.

## Grain and double counting

* Totals: one row per qualified event; `playedMillis` is the sum of reported
  duration.
* `distinctArtists` counts credited `primary_artist` Artists.
* `distinctReleases` counts containing Releases.
* Charts count a play once per credited primary Artist and once per containing
  Release, so a collaboration or a Track on several Releases contributes to more
  than one row. The values are therefore attribution counts, not a unique-play
  total.

## Privacy

Every endpoint derives the listener from the session; there is no cross-account
parameter. Another account's history, totals and charts are not observable. There
is no public or anonymous statistics endpoint.

## Verification

`tests/api_v1.rs::listening_history_and_charts_report_only_qualified_account_plays`
covers qualification filtering, duplicate delivery, unqualified evidence, ordering,
keyset pagination and invalid cursors, recently played distinct Tracks, totals,
charts, UTC versus `America/Chicago` local-day bucketing, account isolation, and
invalid range/limit/timezone rejection.
