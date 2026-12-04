# CLI device authorization

The API implements a headless device authorization grant for the native CLI.
It issues a normal scoped automation credential; it does not bypass route or
scope enforcement.

1. The CLI requests a device/user code with a registered public client id. The
   primary id comes from `MELODEE_DEVICE_CLIENT_ID` (default `melodee-cli`);
   `MELODEE_DEVICE_CLIENT_IDS` lists the additional accepted ids and defaults to
   the first-party clients, so an out-of-the-box server registers `melodee-cli`
   and `meloamp` (the desktop client). The primary id always leads and is always
   accepted, and an explicit list replaces the defaults rather than adding to
   them:

   ```http
   POST /api/v1/auth/device/code
   {"clientId":"melodee-cli","scopes":["catalog.read"]}
   ```

2. It shows `userCode` and the absolute `verificationUri`
   (`{MELODEE_PUBLIC_BASE_URL}/auth/device`). The Auth UI reads
   `GET /auth/device/approval?userCode=...` with an authenticated session to show
   account, client, scopes and expiry, then calls
   `POST /api/v1/auth/device/approve` or `/deny`.

3. The same session may instead deny the pending code with
   `POST /api/v1/auth/device/deny`.

4. The CLI polls `POST /api/v1/auth/device/token` no faster than `interval`.
   While pending the response is `400 authorization_pending`; after approval one
   response contains `accessToken`, which is used as `Authorization: Bearer ...`.
   The grant is consumed exactly once.

Allowed scopes are `catalog.read`, `catalog.favorite.write` and
`playback.report`. Approval/denial is budgeted to 10 attempts per account per 15
minutes; exceed it and the API returns `429 too_many_device_attempts`. Device/user codes are stored as digests; the token is returned
once. No client secret is embedded in the CLI.

This API side is implemented and tested, but the browser approval page (S3-02),
real CLI integration and device/client qualification remain. The guarded
disposable test credential in [CLI bootstrap](cli-bootstrap.md) remains available
for initial C3 integration only.
