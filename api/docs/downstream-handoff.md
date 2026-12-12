# Downstream contract handoff — native API 1.7.0

## Current contract (1.7.0)

- **Contract:** OpenAPI 3.1.0, version `1.7.0`, URL major `1`
- **Artifact:** `api/openapi/v1/openapi.json`
- **SHA-256:** 047e9b422edfe567e60d4699aeac34a3272dd071b36c9877d7787c8fb110c1d5
- **Artifact bytes:** 758,145
- **Surface:** 225 paths / 278 operations / 117 administrative operations /
  339 schemas
- **Source development revision:** `294925e9db315931ddc3821f24ca4f26daef5ec7`
- **Status:** 1.7.0 minor release baseline plus the unpublished working-tree
  Track editor candidate and the ADR-0070 replacement-invitation operation. The
  candidate adds `GET /api/v1/admin/tracks/{track_id}/tags`, `POST
  /api/v1/admin/tracks/{track_id}/tags/write`, optional Track, Release context
  and membership fields on the existing administrator Track PUT (ADR-0069), and
  `POST /api/v1/admin/accounts/{account_id}/invitations`
  (ADR-0070). All are additive under `/api/v1`; the 1.7.0 image remains the
  published baseline, so the next release must be a MINOR.

`1.4.0` adds `DELETE /api/v1/admin/artists/{artist_id}` (optional
`deleteReleases`), `DELETE /api/v1/admin/releases/{release_id}` (optional
`deleteTracks`) and `DELETE /api/v1/admin/tracks/{track_id}`; account profile
editing and custom avatar upload/read/delete under
`/api/v1/admin/accounts/{account_id}/avatar`; and `startedAtMillis` on
`GET /healthz`. All are additive under `/api/v1`. `1.5.2` is a patch implementing
ADR-0058 canonical release identity (edition-suffix folding) with no API surface
change; `1.5.1` is a patch metadata/test correction; `1.5.0` added playback presence, the administrative Now Playing view (`GET
/api/v1/admin/now-playing`, capability `admin_reports`) and self-or-admin account
profiles (`GET /api/v1/profile`, `GET
/api/v1/admin/accounts/{account_id}/profile`); `1.4.9` auto-resolves membership
variant conflicts (ADR-0056); `1.4.4` added the auto-ingest quiescence gate (ADR-0051: enqueue only after two consecutive scans
observe an unchanged content signature); `1.4.1` fixed ingest effect reporting
for review-plus-effect runs. No contract-surface change over `1.4.0`. The deletion
report is a count
summary; shared Tracks are detached rather than deleted by a Release cascade.
Account avatars are authenticated administrator resources, not public artwork.
Clients that ignore unknown response fields need no code change; a strict decoder
must tolerate the new optional `avatarRevision` field and the additional
`startedAtMillis` property.

The remainder of this document preserves the 1.0.0/1.1.0 handoff and adoption
guidance; version-specific claims below are historical unless they refer to the
current contract above.

- **Authoritative artifact:** `openapi/v1/openapi.json`
- **Contract:** OpenAPI 3.1.0, version `1.1.0`, URL major `1`
- **SHA-256:** a4a46e0c855aa854ffffd60f41ea087935d0608f35e9634eca42dc7124e9b96f
- **Artifact bytes:** 521,599
- **Source development revision:** `f77dba9ea1b85bece26cb72b19088f3f41087371`
- **Surface:** 179 paths / 204 operations / 90 administrative operations /
  251 schemas
- **Status:** independent-review remediation candidate for the unpublished
  1.0.0 baseline — **not published, not production-qualified**
- **Policy:** [ADR-0016](../../design/ADR/0016-ecosystem-versioning.md) ·
  [API versioning](api-versioning.md) · [release process](release-process.md)
- **Comparison from the last development revision:**
  [machine-readable](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.json) ·
  [summary](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md)

This is the contract every client must adopt before integrating with the released
API. The 1.8.0 development-era artifact was an internal pre-release revision; it
was never a supported public API version. The 1.0.0 reset changed only release
metadata (version, description, licence metadata, contract status and
provenance). 1.1.0 is the independent-audit corrective candidate; it restores request compatibility and documents additive surface; it changes
only the public-share surface:

| Change | Direction | Consumer action |
|---|---|---|
| `cursor` integer → opaque string | request | pass `nextCursor` back verbatim |
| `nextCursor` integer → opaque string/null | response | stop at `null`; never parse the value |
| `playbackExpiresAtMillis` added (required) | response | use the bounded playback window; a new metadata open renews it |
| `discNumber` added (nullable) | response | use for multi-disc display; ordering is already disc-major |

No other path, operation, schema, authentication, authorization, error or
streaming contract changed. See the
[remediation report](../design/evidence/implementation/remediation-1.0.1.md).

## 1. Read this before changing a version pin

`1.0.0` is numerically lower than `1.8.0`. That is expected: the development-era
series ended, and the official series starts at `1.0.0`. Clients must:

1. Adopt the current artifact explicitly by digest/version (1.4.0; adopt a
   preserved historical baseline only when reproducing that review).
2. Not choose the numerically highest OpenAPI version when both are visible.
3. Not reject the authoritative baseline because its version is lower.
4. Not add a permanent "accept any lower version" or downgrade bypass. A single
   reviewed transition pin from a development-era revision to the current
   artifact is correct; an open-ended bypass is not.

The served contract reports the same value in `info.version`, the
`X-Melodee-API-Version` response header and the `"openapi-1.4.0"` ETag. The URL
major remains `/api/v1`, so the URL alone cannot distinguish a development-era
pin from the release baseline.

## 2. Authoritative artifact and provenance

| Item | Value |
|---|---|
| Repository | `melodee-project/melodee` |
| Path | `api/openapi/v1/openapi.json` |
| Source development revision | `03629db4186d9f3060b39dd8d5059db1ab30c442` |
| Candidate provenance | Working tree based on that revision; the release commit is created by the repository server |
| Contract version | `1.4.0` |
| URL major | `1` |
| SHA-256 | 997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded |
| Previous candidate version | `1.3.3` |
| Previous candidate SHA-256 | `e06ebdae602bbce28239d04efc923ef41d53732ea84f21d9989c695e7d0da8a6` |
| Previous development version | `1.8.0` |
| Previous development SHA-256 | `95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0` |
| Previous source revision | `99148fd3fb5b76ea63e3c65ad60fe618e7037148` |

Acquire the artifact byte-for-byte from the committed revision once available:

```bash
git show 99148fd3fb5b76ea63e3c65ad60fe618e7037148:openapi/v1/openapi.json \
  > contracts/openapi/v1/openapi.json
sha256sum contracts/openapi/v1/openapi.json
# 98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34
```

The source development revision is the development baseline. The release commit
that contains the final artifact is created by the repository server; use that
commit once it exists and record both the commit and the digest. Never hand-edit
the vendored artifact.

## 3. Compatibility requirements

Each application must:

* pin the exact artifact digest and contract version;
* declare `supportedApiContract` independently of its own version (for example
  `>=1.0.0 <2.0.0`, or the reviewed subset it implements);
* declare the required capabilities/scopes separately (for example
  `catalog.read`, `playback.report`, `operations.read`, `admin_jobs`);
* compare the URL major with `/api/v1/capabilities.apiVersion` before use;
* ignore unknown response fields and treat missing optional fields and `null`
  deliberately;
* reject an unsupported URL major rather than guessing;
* treat additive MINOR changes as compatible and MAJOR changes as requiring
  implementation work.

A client pinned to `1.6.2`, `1.7.0` or `1.8.0` must adopt 1.0.0 explicitly. The
previous pin remains in that client's Git history as engineering evidence; it is
not a supported public API version.

## 4. Authentication and functional integration requirements

These requirements are unchanged from the completed backend except where noted;
they are repeated because all five clients must re-verify them against 1.0.0.

### Browser applications (Auth UI, Admin UI)

1. Discover enabled methods from `GET /api/v1/auth/capabilities`; offer only
   enabled methods and explain `passkey.protectedStorageWritable=false` as an
   operator prerequisite.
2. Magic-link, recovery, passkey sign-in, bootstrap and Google browser callbacks
   return **cookies only**, not a JavaScript-reachable bearer. Delete any code
   that reads a token from those responses.
3. Send `X-CSRF-Token` on cookie-authenticated mutations and use the same origin.
   A foreign-origin cookie refresh is rejected with `403`.
4. Refresh may present the cookie with no body. Keep the browser session boundary;
   never persist a bearer in `localStorage`, `sessionStorage`, a URL or a log.
5. Passkey flows: discoverable sign-in, recent-auth step-up
   (`/auth/passkeys/step-up/start|finish`) and label editing through
   `PUT /auth/passkeys/{passkey_id}`. The published list exposes `label`,
   `createdAtMillis` and `lastUsedAtMillis`, not protected-object identifiers.
6. Google native sign-in is for native clients; browser Google sign-in requires a
   same-origin `MELODEE_AUTH_BROWSER_RETURN_URL` and returns `303` with cookies.
7. Scope/capability denial is an authorization result: surface it, never retry it
   as transient.

### Native applications (CLI, Android, MeloAmp)

1. Keep the opaque bearer out of logs and plain files. Browser code must not use
   the native bearer; native code must not depend on cookies.
2. Device authorization for the CLI uses the device grant; the CLI must not
   implement a browser sign-in path that stores a bearer.
3. Refresh before `rotateAtMillis`; implement single-flight refresh and one
   bounded retry. A rotated credential does not interrupt an in-flight ranged
   stream. Treat `401` after one refresh as re-authentication.
4. Google native sign-in: `POST /auth/google/sign-in/nonce`, pass the nonce to
   Google Sign-In, then `POST /auth/google/sign-in/token`. An unlinked identity
   returns `401`; never create an account client-side.
5. Passkey step-up is available for sensitive actions; biometric unlock stays a
   client-side convenience over a valid session, not a new API credential.
6. Automation credentials are scoped and revocable. Disabling an account
   immediately invalidates its automation credentials.

## 5. Client-specific instructions

### 5.1 `melodee-cli`

1. Re-vendor the 1.0.0 artifact and update `EXPECTED_SHA256`, the expected
   contract version and the expected version header/ETag in
   `scripts/check-openapi.py` and `src/contract.rs`.
2. Regenerate typed bindings and review the artifact comparison. No called
   operation was removed.
3. Device login is unchanged: request only the scopes a command needs
   (`catalog.read`, `catalog.favorite.write`, `playback.report`,
   `reporting.read`; `operations.read/write` for administrative commands).
4. Read `rotateAtMillis` for the refresh deadline and implement single-flight
   refresh plus one bounded retry.
5. Account-administration commands require `operations.read/write` **and** the
   account's `admin_accounts` capability. The CLI may adopt them only when the CLI
   owner implements and tests them.
6. Add `melodee --version` output that reports the CLI's own version (Calendar
   Versioning), not the API version. Print the API contract separately if useful.
7. Adopt CalVer `YYYY.M.PATCH` at the next actual release; declare the supported
   API contract range in release metadata.
8. Run unit, contract and disposable live tests against a 1.0.0 server. The live
   check must compare the served bytes and version header with the vendored
   artifact.

### 5.2 `melodee-auth-ui`

1. Re-vendor the artifact, regenerate `src/api/schema.d.ts` with the pinned
   generator, and update `contracts/openapi/PROVENANCE.json` and
   `contracts/API-BASELINE.md` to 1.0.0 / `98abbf13…`.
2. Implement cookie-only session handling for magic link, recovery, passkey
   sign-in, bootstrap and Google callback. Remove token reads from those
   responses.
3. Add passkey sign-in, label editing and step-up. Handle
   `403 reauthentication_required` as a prompt, not a generic failure.
4. Keep the CSRF header contract and same-origin refresh.
5. Discover capabilities; do not offer disabled methods.
6. Adopt CalVer `YYYY.M.PATCH` from the actual release month, and declare the
   supported contract/capabilities separately.
7. Run the Auth UI contract check and its disposable live suite against 1.0.0,
   including a replay and a foreign-origin refresh negative test.

### 5.3 `melodee-admin-ui`

1. Re-vendor the artifact and regenerate types. The admin surface now includes
   account lifecycle, inventories, review evidence, metrics, notifications,
   reports and the S4/S5 administrative operations. Do not invent routes; every
   called operation must exist in the 1.0.0 artifact with a concrete response
   schema.
2. Account administration: list/inspect/enable/disable, grant/revoke
   capabilities, revoke sessions. Show `409 cannot_change_own_status` and
   `409 last_account_administrator` as guard rails, not retryable failures.
   Warn that disabling an account revokes sessions and automation credentials.
3. MQL, playlists, listener state, history/statistics, public shares and
   compatibility credentials are implemented on the API and available to the
   Admin UI where the product design assigns them; they were previously listed as
   unavailable. Do not expose internal identifiers or owner tokens.
4. Keep the browser cookie/CSRF boundary; never store a bearer.
5. Adopt CalVer `YYYY.M.PATCH` and declare the supported contract/capabilities.
6. Run contract tests and a disposable live admin workflow; verify 403/409
   behavior and that no unpublished route is called.

### 5.4 `melodee-android-app`

1. Re-vendor/regenerate from the 1.0.0 artifact; every called operation must be
   present with a concrete response schema.
2. Keep the bearer in the Android Keystore. Do not add cookie handling.
3. Google sign-in: nonce → Google Sign-In → token exchange; never create an
   account client-side.
4. Refresh before `rotateAtMillis` with single-flight rotation; handle `401` with
   one retry then re-authentication. Keep playback continuity across rotation.
5. Passkey step-up may gate sensitive actions; biometric unlock remains local.
6. **Versioning:** set `versionName` to CalVer `YYYY.M.PATCH` determined at
   release time and keep `versionCode` independently and strictly monotonically
   increasing. Do not derive `versionCode` from CalVer.
7. Preserve the application ID, signing key and update channel. The first CalVer
   release must upgrade an installed build correctly; publish a version that sorts
   above the replaced build for the distribution channel in use, and never reuse a
   published version.
8. Declare the supported API contract range and required capabilities in the app
   release metadata, independent of `versionName`/`versionCode`.
9. Verify on a disposable server and, separately, on a physical device for the
   remaining qualification gates (Android Auto, background/foreground, offline).

### 5.5 `meloamp`

1. Re-vendor/regenerate from the 1.0.0 artifact and run its contract check.
2. Keep the bearer in the OS credential store, never a plain configuration file.
   Refresh with single-flight rotation; ranged playback and playback reporting are
   unchanged.
3. Google native sign-in is available as above; browser-like token storage is not
   acceptable.
4. **Versioning:** adopt CalVer `YYYY.M.PATCH` from the actual release month.
   Preserve the installer identity, signing key, update channel and release
   history. The updater must see the first CalVer release as newer than the
   version it replaces; verify against the actual updater, not a semver library
   assumption. Never reuse or retroactively rewrite a published version.
5. Declare the supported API contract range and capabilities separately from the
   MeloAmp version.
6. Re-run desktop playback, refresh/revocation and recovery tests against a
   disposable 1.0.0 server. Real-device qualification remains external.

## 6. Required verification for every client

Before declaring the integration complete:

1. The vendored artifact SHA-256 equals
   997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded and its
   `info.version` is `1.4.0`.
2. Every operation the client calls exists in the artifact with a concrete
   response schema; no client call targets an unpublished route.
3. Response schemas are validated (or typed bindings generated) from the artifact.
4. Contract tests run against the pinned artifact, not only mocks.
5. A disposable live API (not production) is used for authentication, refresh,
   streaming, playlist/history and negative authorization checks.
6. The served `GET /api/v1/openapi.json` bytes equal the vendored artifact; the
   `X-Melodee-API-Version: 1.4.0` header and `"openapi-1.4.0"` ETag are asserted.
7. Browser clients never read a session bearer from a response; native clients
   never rely on cookies.
8. `1.0.0` is adopted explicitly, with no permanent downgrade bypass.

## 7. Versioning policy summary

* `melodee-api`: Semantic Versioning; first baseline `1.0.0`; PATCH corrections,
  MINOR compatible additions, MAJOR breaking contract changes; `/api/v1`
  preserved.
* `melodee-cli`, `melodee-auth-ui`, `melodee-admin-ui`, `melodee-android-app`,
  `meloamp`: Calendar Versioning `YYYY.M.PATCH`, unpadded month, PATCH starting
  at zero each month, determined by the actual release date, independent of the
  API and of each other.
* API contract/capability support is declared separately from application
  versions.
* Android `versionCode` is independent and monotonic.
* MeloAmp preserves its published upgrade identity and release history.
* No future release date may be assigned in advance.

## 8. Not yet available

* No published container image, binary, package, GitHub release or API tag.
* No production deployment, real historical import (S6-04) or production cutover
  (S6-05); both remain on HOLD.
* Real library/NAS/provider/Google/SMTP/Telegram/hardware-passkey and named
  compatibility-client qualification remain external.
* The API stays headless; recipient pages, Admin UI and Auth UI are separate
  applications in their own repositories.
* Do not implement clients against unpublished routes merely because a similar
  route appears in design documents.

## 9. History

* `1.6.0` → `1.6.2`: development-era formatting correction, queued storage move,
  self-revoke.
* `1.6.2` → `1.7.0`: development-era administrative inventories, session refresh,
  notification status, bounded subprocess output.
* `1.7.0` → `1.8.0`: development-era authentication remediation, account
  lifecycle, listener state/MQL/playlists/portability/history, sharing,
  notifications, compatibility adapters and deployment candidate.
* `1.8.0` → `1.0.0`: release-baseline reset with no functional wire-contract
  change; the first supported baseline.

## 10. Dynamic playlist consumer handoff (contract `1.3.0` candidate)

Authoritative artifact SHA-256: `997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded`.

Android/MeloAmp are independent repositories and were not modified. A client that
adopts the dynamic playlist feature must:

* use `listDynamicPlaylistDefinitions`/`getPlaylistMetadata` before evaluation and
  render server `permissions` rather than inferring authority;
* create definitions with an `Idempotency-Key` generated once per attempt and
  retry the same key after a lost response; never enable scope editing after
  creation (copy creates a new identity);
* begin at most one explicit evaluation, keep `evaluationId` for Next/Previous,
  send explicit desired state for activation, and treat
  `evaluation_definition_changed`, `evaluation_privacy_changed`,
  `evaluation_catalog_changed` and `evaluation_expired` as refresh-required;
* label random-order refresh as a new shuffle rather than silently reshuffling;
* keep definition export (`melodee-dynamic-playlist/1`) distinct from a complete
  `melodee-playlist-snapshot/1` export of the caller's own session;
* manage community rating-sharing only through the current-account
  `/api/v1/listener/community-sharing` resource and always show that opting in
  contributes rating existence, not identity, value or count.

Retained-device and real-corpus qualification remain pending; this section is
contract guidance, not evidence that those clients were adapted.
