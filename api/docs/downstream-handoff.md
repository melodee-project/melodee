# Downstream contract handoff — native API 1.10.0

## Current contract (1.10.0 release baseline)

- **Contract:** OpenAPI 3.1.0, version `1.10.0`, URL major `1`
- **Artifact:** `api/openapi/v1/openapi.json`
- **SHA-256:** ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e
- **Artifact bytes:** 799,075
- **Surface:** 234 paths / 287 operations / 126 administrative operations /
  363 schemas
- **Source development revision:** `62108aa` (the revision embedded in the
  artifact's provenance; the release-baseline commit is created later by the
  repository server)
- **Served:** `GET /api/v1/openapi.json`, `X-Melodee-API-Version: 1.10.0`,
  `ETag: "openapi-1.10.0"`
- **Status:** the **1.10.0 release baseline**, a MINOR additive release over the
  published 1.7.0 contract (tag `v1.7.0`). It is published with the 1.10.0 release
  (API tag `v1.10.0`, GHCR image, GitHub release). Production qualification remains
  a separate gate.
- **ADRs:** ADR-0069 through ADR-0074 are **Accepted** (2026-12-12)

The release adds twelve administrative operations under `/api/v1`:

| Operation | ADR | Migration |
|---|---|---|
| `POST /api/v1/admin/reviews/bulk-delete` | ADR-0072 (Accepted 2026-12-12) | 0101 indexes, 0103 evidence link |
| `POST /api/v1/admin/artists/{artist_id}/merge/preview` | ADR-0074 | 0104 |
| `POST /api/v1/admin/artists/{artist_id}/merge` | ADR-0074 | 0104 |
| `GET /api/v1/admin/artist-merges` | ADR-0074 | 0104 |
| `GET /api/v1/admin/artist-merges/{merge_id}` | ADR-0074 | 0104 |
| `GET /api/v1/admin/reports/releases/missing-artwork` | ADR-0054/ADR-0066 | — |
| `GET /api/v1/admin/reports/artists/missing-artwork` | ADR-0054/ADR-0066 | — |
| `GET /api/v1/admin/configuration` | ADR-0073 (Accepted 2026-12-12) | 0102 |
| `GET /api/v1/admin/doctor` | ADR-0073 (Accepted 2026-12-12) | 0102 |
| `GET /api/v1/admin/tracks/{track_id}/tags` | ADR-0069 | 0100 |
| `POST /api/v1/admin/tracks/{track_id}/tags/write` | ADR-0069 | 0100 |
| `POST /api/v1/admin/accounts/{account_id}/invitations` | ADR-0070 | — |

Migrations `0100`–`0104` are forward-only: `0100` Track metadata editor
(ADR-0069), `0101` open-review-queue indexes, `0102` default administrator
notification subscriptions, `0103` review-to-Track/Release evidence link, and
`0104` saved Artist merge report. The same candidate also carries the earlier
additive Track metadata/tag-writeback operations (ADR-0069) and the
re-issue-invitation operation (ADR-0070); all are additive under `/api/v1`.

The 1.10.0 baseline is a MINOR additive release; the next contract change that
leaves it must be a MINOR (or a new URL major only if it is incompatible).
`GET /api/v1/admin/reviews` also returns the optional `reasonCounts` and
`openTotal` fields, and the catalog report adds `tracksWithoutPreferredAsset`;
strict decoders must ignore unknown fields. The required-response-field additions
(`TrackMembershipRef`, `ReportCatalog`) are recorded in the owner decision in
`design/evidence/2026-12-13-contract-1.10.0-required-response-fields.md`.

### Historical 1.4.0–1.5.2 context

The 1.4.0–1.5.2 increments added administrative Artist/Release/Track deletion,
account profile editing and avatars, the `/healthz` `startedAtMillis` field,
playback presence and account profiles. They are additive history and were never
published. This section is historical; the current surface is the 1.7.0 candidate
above.

### Historical development-era baseline

An earlier internal 1.10.0 development artifact was a metadata-only pre-release
revision; it was never a supported public API version. The 1.0.0 reset changed
only release metadata (version, description, licence metadata, contract status and
provenance). The 1.1.0 corrective candidate changed only the public-share
surface:

| Change | Direction | Consumer action |
|---|---|---|
| `cursor` integer → opaque string | request | pass `nextCursor` back verbatim |
| `nextCursor` integer → opaque string/null | response | stop at `null`; never parse the value |
| `playbackExpiresAtMillis` added (required) | response | use the bounded playback window; a new metadata open renews it |
| `discNumber` added (nullable) | response | use for multi-disc display; ordering is already disc-major |

No other path, operation, schema, authentication, authorization, error or
streaming contract changed in that historical reset. See the
[remediation report](../design/evidence/implementation/remediation-1.0.1.md).
Both baselines remain unpublished history, not the current pin.

## 1. Read this before changing a version pin

Clients must adopt the current `1.10.0` baseline explicitly:

1. Adopt the current artifact explicitly by digest/version (the 1.10.0 release
   baseline; adopt a preserved historical baseline only when reproducing that
   review).
2. Not choose the numerically highest OpenAPI version when several are visible.
3. Not reject the authoritative baseline because its version is lower than a
   development-era artifact.
4. Not add a permanent "accept any lower version" or downgrade bypass. A single
   reviewed transition pin from a development-era revision to the current
   artifact is correct; an open-ended bypass is not.

The served contract reports the same value in `info.version`, the
`X-Melodee-API-Version` response header and the `"openapi-1.10.0"` ETag. The URL
major remains `/api/v1`, so the URL alone cannot distinguish a development-era
pin from the current baseline.

## 2. Authoritative artifact and provenance

| Item | Value |
|---|---|
| Repository | `melodee-project/melodee` |
| Path | `api/openapi/v1/openapi.json` |
| Source development revision | `62108aa` (the revision embedded in the artifact) |
| Baseline provenance | Working tree based on that revision; the release commit is created by the repository server |
| Contract version | `1.10.0` |
| URL major | `1` |
| SHA-256 | ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e |
| Artifact bytes | 799,075 |
| Surface | 234 paths / 287 operations / 126 administrative / 363 schemas |
| Previous published contract | `1.7.0`, SHA-256 `2bc46056b785dcd8d1a5656ce49aae52fe4d991deb065c5ea2a759a2235c635c` (tag `v1.7.0`) |
| Earlier development artifact | `1.10.0` metadata-only revision, SHA-256 `95ef6337…` (never published) |

Acquire the artifact byte-for-byte from the recorded revision (or the
repository-server commit that contains it):

```bash
git show 62108aa14b49761b9bcaecf3bc7a197295bc3a74:api/openapi/v1/openapi.json \
  > contracts/openapi/v1/openapi.json
sha256sum contracts/openapi/v1/openapi.json
# ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e
```

The source development revision is the baseline embedded in the artifact. The
release commit that contains the final artifact is created by the repository
server; use that commit once it exists and record both the commit and the digest.
Never hand-edit the vendored artifact.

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

A client pinned to a development-era revision (for example `1.6.2`) or to a prior
release must adopt the current `1.10.0` baseline explicitly. The previous pin
remains in that client's Git history as engineering evidence.

## 4. Authentication and functional integration requirements

These requirements are unchanged from the completed backend except where noted;
they are repeated because all five clients must re-verify them against the current candidate.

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

## 5. Historical client-specific instructions (1.0.0-era)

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
7. Run the Auth UI contract check and its disposable live suite against the
   current candidate,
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
   disposable current-candidate server. Real-device qualification remains external.

## 6. Required verification for every client

Before declaring the integration complete:

1. The vendored artifact SHA-256 equals
   ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e and its
   `info.version` is `1.10.0`.
2. Every operation the client calls exists in the artifact with a concrete
   response schema; no client call targets an unpublished route.
3. Response schemas are validated (or typed bindings generated) from the artifact.
4. Contract tests run against the pinned artifact, not only mocks.
5. A disposable live API (not production) is used for authentication, refresh,
   streaming, playlist/history and negative authorization checks.
6. The served `GET /api/v1/openapi.json` bytes equal the vendored artifact; the
   `X-Melodee-API-Version: 1.10.0` header and `"openapi-1.10.0"` ETag are asserted.
7. Browser clients never read a session bearer from a response; native clients
   never rely on cookies.
8. The `1.10.0` baseline is adopted explicitly, with no permanent downgrade bypass,
   and recorded as the published release baseline.
9. A client that consumes Artist merge accepts that the source Artist/Release IDs
   are hard-deleted with no redirect (ADR-0074) and refreshes stored references
   rather than retrying a `404`.

## 7. Versioning policy summary

* `melodee-api`: Semantic Versioning; PATCH corrections, MINOR compatible
  additions, MAJOR breaking contract changes; `/api/v1` preserved.
* `melodee-cli`, `melodee-auth-ui`, `melodee-admin-ui`, `melodee-android-app`,
  `meloamp`: Calendar Versioning `YYYY.M.PATCH`, unpadded month, PATCH starting
  at zero each month, determined by the actual release date, independent of the
  API and of each other.
* API contract/capability support is declared separately from application
  versions.
* Android `versionCode` is independent and monotonic.
* MeloAmp preserves its published upgrade identity and release history.
* No future release date may be assigned in advance.

## 8. Release and qualification status

* The 1.10.0 release publishes the container images, the GitHub release and the API
  tag `v1.10.0`; production deployment is a separate, owner-authorized step.
* Real library/NAS/provider/Google/SMTP/Telegram/hardware-passkey and named
  compatibility-client qualification remain external.
* The API stays headless; the Admin UI, Auth UI and CLI are separate applications
  in this monorepo (with independent builds), and recipient share pages remain a
  downstream surface.
* Do not implement clients against unpublished routes merely because a similar
  route appears in design documents.

## 9. History

* `1.6.0` → `1.6.2`: development-era formatting correction, queued storage move,
  self-revoke.
* `1.6.2` → `1.7.0`: administrative inventories, session refresh, notification
  status, bounded subprocess output. `1.7.0` was published as tag `v1.7.0`.
* `1.7.0` → `1.10.0`: the Track metadata editor, Artist merge, review-queue bulk
  deletion, missing-artwork reports, System Doctor, configuration projection,
  invitation re-issue, drop janitor (ADR-0067), DSF ingest (ADR-0068) and
  embedded-tag year recognition — a MINOR additive release.

## 10. Dynamic playlist consumer handoff (contract `1.3.0` candidate)

Authoritative artifact SHA-256 for this historical 1.3.0 candidate:
`997bd040bfa898b800e831d3752886d1b1c24ced785ca4b5c8d1f508075bfded`.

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
