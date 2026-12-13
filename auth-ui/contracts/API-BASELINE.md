# API contract baseline — Melodee native API 1.0.1

> **Historical baseline — not regenerated.** This file records the `1.0.1`
> independent-review remediation candidate. The current Auth UI pin is API
> `1.7.0`, artifact SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8` (799,548
> bytes; 234 paths / 287 operations / 126 administrative / 363 schemas), and the
> application version is CalVer `2026.12.0` (`initial-release`, `not-published`).
> Two rows below are stale as current claims: contacts now have a removal
> operation (`DELETE /api/v1/auth/contacts/{id}`, recent auth, last-usable-path
> protected) and the CLI now vendors `1.7.0`. The live evidence referenced here is
> the `1.0.0`/`1.0.1` qualification; `1.7.0` re-qualification is pending.

The Auth UI is pinned to the `1.0.1` independent-review remediation candidate for
the Melodee API. This file records exactly what was verified, what the UI relies
on, and which upstream limitations remain. It is evidence, not a second source of
truth: the vendored artifact and the committed API source govern.

## Verified upstream revision

| Item | Value |
|---|---|
| Repository | `melodee-project/melodee` |
| Revision | `0267c458207082337d9baf1130deeb65f43c9d4a` (committed `2026-12-01T05:58:37-06:00`) |
| Tag | none for `1.0.1`; the only tag is `v1.0.0` (annotated tag object `ab66dfc2…`) |
| Source development revision | `f77dba9ea1b85bece26cb72b19088f3f41087371` (`v1.0.0` tag target) |
| Artifact | `openapi/v1/openapi.json` |
| Contract version | `1.0.1` |
| OpenAPI | `3.1.0` |
| URL major | `1` |
| SHA-256 | `9241a9ab0606c30518d4d904d4dae1d1ea968414daf2d313c9eb9aaedf8d5281` |
| Artifact bytes | 440,301 |
| Surface | 159 paths / 183 operations / 76 administrative operations / 214 schemas |
| Status | independent-review remediation candidate; **not published, not production-qualified** |

The committed revision, byte count, digest, version and surface were verified
before the pin was adopted. The previous Auth UI pin was the never-published
`1.0.0` baseline (`98abbf13…`, tag `v1.0.0` / `f77dba9e…`), itself a transition
from development-era `1.6.2` (`78db671e…`). The explicit `1.0.0` -> `1.0.1`
transition is recorded in [`openapi/PROVENANCE.json`](openapi/PROVENANCE.json);
there is no open-ended version downgrade or "accept anything lower" rule.

`1.0.1` changes public-share pagination to stable composite string cursors and
adds a bounded playback-authorization window (`playbackExpiresAtMillis`). No
authentication, authorization, session or account operation changed. Live
re-qualification against the `1.0.1` artifact is pending; the recorded live
evidence was produced against `1.0.0`.

## Application compatibility declaration

`release-metadata.json` declares:

* application version `2026.11.0-rc.0` (CalVer, not related to the API version);
* supported API contract `>=1.0.0 <2.0.0`;
* the required capability list, including public auth capability discovery,
  cookie browser sessions, magic links, recovery, passkeys, device
  authorization, contacts, identities, sessions, automation credentials,
  compatibility credentials and bootstrap.

At runtime the UI reads the public `GET /api/v1/auth/capabilities` document and
the public served OpenAPI document. It rejects a non-v1 major or an out-of-range
contract before offering any method. The authenticated
`GET /api/v1/capabilities` operation is not used from a public sign-in page.

## Required operations

The contract gate requires every operation the UI calls, including:

* `getAuthCapabilities`, `refreshSession`, `logoutSession`;
* `requestMagicLink`, `confirmMagicLink`, `requestRecovery`,
  `confirmRecovery`, `completeInstallationBootstrap`;
* `describeDeviceAuthorization`, `approveDeviceAuthorization`,
  `denyDeviceAuthorization`;
* passkey list, registration start/finish, discoverable sign-in start/finish,
  step-up start/finish, label update and revocation;
* Google sign-in start/finish, link start/finish and authenticated link;
* contacts list/enroll/verify, identities list/unlink, sessions list/revoke and
  revoke-other-sessions;
* automation credential list/issue/revoke and compatibility credential
  list/create/revoke.

The generated bindings in `src/api/schema.d.ts` come from the vendored artifact.
Runtime Zod adapters validate the responses the UI consumes; they never invent a
missing endpoint or field.

## Upstream gaps and observations

These are observed against the tagged implementation and source, not invented:

1. **Contacts, identities and account sessions publish no response schema.**
   Their OpenAPI `200` responses have only a description. The UI validates the
   actual committed DTOs (`ContactDto`, `IdentityDto`, `SessionDto`) narrowly at
   runtime. Upstream should publish those schemas.
2. **Google browser linking has no UI return path.** One
   `MELODEE_GOOGLE_REDIRECT_URI` is shared by the link and sign-in flows, and the
   browser link callback returns JSON. The Auth UI therefore uses the documented
   account-bound nonce plus `POST /api/v1/auth/google/link` with a Google ID
   token obtained by Google Identity Services. Browser Google **sign-in** uses
   the API authorization-code flow and its configured return URL.
3. **Google capabilities do not publish the public OAuth client ID.** The Auth UI
   build accepts the public client ID as `VITE_GOOGLE_CLIENT_ID`; it must match
   the API's `MELODEE_GOOGLE_CLIENT_ID`. This is a public identifier, never a
   client secret.
4. **Google callback errors are JSON API responses.** Provider cancellation or
   an unlinked identity leaves the browser on the API callback JSON rather than
   a UI route. The UI cannot intercept that cross-origin return; operator
   documentation records the limitation.
5. **An unknown authenticated API route returns an empty 404, not the JSON error
   envelope.** It is still never SPA HTML. The UI's deployment verification
   asserts the no-HTML property and records the envelope gap.
6. **Session revocation does not require recent authentication.** The API owns
   this policy; the UI displays current/other sessions and does not fabricate a
   stronger client-side check.
7. **Contacts have no deletion operation.** The contacts page says so instead of
   inventing one.
8. **The CLI at pinned commit `aaaeb46` still declares contract `1.6.2` and
   rejects a 1.0.1 server as older than its pin.** The device wire flow is
   unchanged; the Auth UI integration suite proves the grant with a
   deterministic native client and records the CLI joint test as pending
   upstream adoption.

## Resolved development-era passkey gaps

The 1.0.0 baseline, unchanged by the 1.0.1 remediation, resolves the previous A4
blockers:

* `POST /api/v1/auth/passkeys/sign-in/finish` selects the browser/native response
  shape and sets HttpOnly session and CSRF cookies for browsers; no browser
  bearer is returned.
* `GET /api/v1/auth/passkeys` publishes `id`, optional `label`,
  `createdAtMillis`, `lastUsedAtMillis`, counter, transports and backup state,
  with no protected-object or raw credential identifiers.
* `PUT /api/v1/auth/passkeys/{id}` sets or clears a label.
* `POST /api/v1/auth/passkeys/step-up/start|finish` provides a genuine
  recent-authentication step-up and refreshes session freshness.
* `GET /api/v1/auth/capabilities` publishes enabled methods, RP configuration and
  `passkey.protectedStorageWritable`, so the UI can explain an operator
  prerequisite instead of offering a broken ceremony.
* The passkey sign-in flow cookie is cleared after use.

## Provenance and redistribution

The artifact is vendored byte-for-byte for contract generation and verification.
Its upstream `info` metadata declares a proprietary licence; this repository does
not relicense it. The owner must confirm redistribution terms before publishing a
release package that contains the artifact. The application source remains under
the repository's MIT licence.
