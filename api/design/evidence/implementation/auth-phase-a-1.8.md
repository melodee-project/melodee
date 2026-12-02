# Phase A — authentication remediation evidence (candidate 1.8.0)

**Date:** 2026-11-30 (America/Chicago)
**Starting HEAD:** `a2865c5` (clean)
**Candidate:** working tree; no commit created by the agent.
**Scope:** the authorized authentication phases A1–A6 plus the administrative
account lifecycle gap. Automated and disposable verification only; this is not a
production or independent-security approval.

## 1. What was actually wrong

The separate `melodee-auth-ui` A4 verification selected the API tree at `480eb9e`
and found eight passkey defects (`PG-01`–`PG-08`). Independent inspection of this
tree reproduced the root cause of `PG-01`: every interactive sign-in returned the
opaque session bearer in JSON **and** set cookies. A browser has no safe place for
that bearer, so the Auth UI correctly refused to implement passkey sign-in.

Two further gaps were confirmed by inspection rather than reported by the UI:

* passkey step-up did not refresh session freshness (`PG-04` was a real missing
  capability, not a documentation gap);
* automation credentials kept working after an account was disabled, because
  `automation::authenticate` never joined account status.

## 2. Implemented changes

### Browser/native session boundary (A1, PG-01)

* `src/http/api/session_issue.rs`: one issuance helper; browser detection from
  `Origin`/`Sec-Fetch-*`; browser response = cookies only; native = bearer only.
* Applied to magic-link confirm, recovery confirm, passkey sign-in finish, Google
  callback, refresh and bootstrap.
* Refresh accepts a browser cookie with no body and enforces same-origin; native
  `accessToken` compatibility preserved.
* Google browser callback `303`-redirects when
  `MELODEE_AUTH_BROWSER_RETURN_URL` is configured (same-origin validated at
  startup).
* ADR 0009 and `docs/browser-sessions.md`.

### Passkeys (A2, PG-02–PG-08)

* Migration `0048`: `label` column and `step_up` ceremony purpose.
* `GET /auth/passkeys` now publishes `id`, `label`, `createdAtMillis`,
  `lastUsedAtMillis`, `signCount`, `transports`, `backedUp`; no `objectId` or
  `credentialId` (PG-03, PG-05).
* `PUT /auth/passkeys/{id}` label editing (recent-auth; bounded 100 chars).
* `POST /auth/passkeys/step-up/start|finish`: a real assertion refreshes the
  current session's freshness via `durable::reauthenticate`; ceremony one-time;
  audit event `auth.step_up` (PG-04).
* Passkey sign-in clears the one-time flow cookie (PG-08).
* `GET /auth/capabilities` publishes RP id/origin and writable protected storage
  (PG-06, PG-07).
* Concrete request/response/error schemas for all passkey operations (PG-02).

### Refresh lifecycle (A3)

Existing rotation/replay/expiry/disable/concurrency behavior retained and
re-verified. Added browser cookie rotation, foreign-origin rejection, no-body
refresh, and explicit `rotateAtMillis`/`sessionExpiresAtMillis`. Automation
credentials were already rejected by `/auth/refresh`; that separation is
unchanged.

### Google and account lifecycle (A4)

* New `auth_google_sign_in_nonce` (migration `0050`) with bounded outstanding
  nonces, digest-only storage and one-time consumption.
* `POST /auth/google/sign-in/nonce` and `/auth/google/sign-in/token` for native
  clients; identity must already be linked, disabled accounts are refused, and
  the provider token is never a Melodee credential.
* Administrative account lifecycle (`admin_accounts`): list/detail, enable/
  disable, capability grant/revoke, session revocation. Self-change and
  last-administrator guards.
* **Security fix:** disabled accounts can no longer use automation credentials.

### Bootstrap (A5)

* Migration `0049`, `store::bootstrap`, `bootstrap_cli`, `POST /auth/bootstrap`,
  `docs/bootstrap.md`.
* One-time 256-bit challenge printed by a local operator command; only the digest
  is stored; completion is atomic; resume replaces a pending challenge; a
  completed installation with a verified sign-in path cannot be re-opened.

### Security review package (A6)

`docs/s3-05-review-package.md` carries a 1.8.0 addendum with the new attack
surface and the negative tests already executed. **No independent reviewer has
examined this package.** It is not an approval.

## 3. Verification

Automated, in the full unfiltered gate plus these focused additions:

| Test | Proves |
|---|---|
| `magic_link_request_never_enumerates_and_confirms_one_time_sessions` | Browser response has no token and sets `HttpOnly` cookies; native response has a bearer and no cookies; CSRF/origin still enforced |
| `browser_refresh_rotates_the_cookie_without_exposing_a_bearer` | Cookie-only rotation, no JSON token, foreign origin 403, empty body 401 |
| `passkey_step_up_refreshes_recent_authentication_and_credential_metadata` | Label/created/last-used metadata, no object ids, stale session 403, real assertion step-up, replay 409 |
| `installation_bootstrap_is_one_time_and_resumable_only_without_a_sign_in_path` | One-time completion, admin capabilities, 409 after completion, resume and final guard |
| `administrative_accounts_manage_lifecycle_capabilities_and_sessions` | Capability gating, self/last-admin guards, disablement revokes sessions and automation credentials |
| `native_google_sign_in_validates_nonce_identity_and_account_state` | Verified ID token with local JWKS, one-time nonce, replay 401, disabled account 401, no account creation |
| `authentication_boundary_responses_validate_against_published_schemas` | Every authentication response validates against 1.8.0 schemas |
| `every_mounted_native_operation_is_published` (contract) | Bidirectional route/artifact drift: all 13 new operations are published and every mounted route is in the artifact |

Database migrations `0048`–`0050` were applied and checksum-verified on a
disposable PostgreSQL cluster; the `database` suite asserts 50 migrations.

The exact precheck invocation, exit code, counts and literal `RESULT:` line for
the final candidate are recorded in the completion report for this session and
must not be inferred from this file.

## 4. What this evidence does not prove

* No real browser, reverse proxy, TLS terminator or trusted-proxy configuration.
* No physical or synced passkey; the virtual authenticator is an Ed25519 fixture.
* No live Google credential, JWKS or account; a static RSA/JWKS fixture is used.
* No independent security review, penetration test or production exposure.
* No real device/playback continuity run for the native refresh rules.
* The operator bootstrap procedure has not been run on production-like
  infrastructure, and the interrupted-run path is proven by tests, not a host
  reboot exercise.
