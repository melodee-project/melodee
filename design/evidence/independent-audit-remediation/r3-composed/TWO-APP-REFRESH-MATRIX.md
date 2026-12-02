# Two-application refresh coordination matrix (2026-12-02)

Composed stack `corrective-r9-105549`; Chromium; Admin UI and Auth UI open in
one browser context with the shared cookie jar and real edge/API.

The harness forced both documents to receive one 401 for their first API call,
then delayed the refresh response by 600 ms. Results:

| Scenario | Refresh requests | Replay 401 | Admin authenticated | Auth authenticated | Old cookie rejected |
|---|---:|---:|---:|---:|---:|
| Web Locks enabled | 1 | 0 | 200 | 200 | 401 |
| Web Locks disabled (`navigator.locks` removed) | 1 | 0 | 200 | 200 | 401 |

Both runs passed **6/6** checks. The pre-rotation cookie was rejected after the
rotation, proving replay detection and family revocation remain intact.

The dropped-response retry path is covered at the persistence layer by
`durable_sessions_rotate_replay_and_revoke_across_requests`: rotation commits,
replay of the consumed token is recorded as replay evidence and revokes the
family, and the replacement token is revoked. No second usable grant exists. A
true browser network-loss simulation was not reproducible with Playwright's
cookie-jar behavior, but the fail-closed server invariant is tested directly.

## Dropped-response probe (inconclusive as a true loss)

A probe attempted to discard the refresh response after the server rotated.
Playwright's `route.fetch()` shared the browser cookie jar, so the rotated cookie
still reached the context; the applications remained authenticated and the
pre-rotation cookie was rejected. This did **not** simulate a true lost response
and is not counted as evidence. A genuine network-loss case (response never
reaches the browser, retry with the consumed credential) remains the only open
SEC-07 scenario and must be proven fail-closed on a browser that cannot recover
the cookie out of band.
