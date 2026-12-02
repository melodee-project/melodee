> **Historical evidence (development-era contract 1.6.2).** PG-01/PG-04 and the
> metadata gaps are resolved in API 1.0.0. Current passkey evidence is in
> [`A4-LIVE-REPORT.json`](A4-LIVE-REPORT.json) and the
> [`MASTER-COMPLETION-AUDIT.md`](MASTER-COMPLETION-AUDIT.md).

# A4 — Passkey authentication and management report

**Date:** 2026-11-30 UTC (2026-11-29/30 America/Chicago)
**Result:** A4 implemented and verified to the maximum extent supported by the
actual API: passkey enrollment, listing, revocation, recent-auth enforcement,
last-path protection and negative WebAuthn ceremonies pass in a real browser
against the real API. **AC-31 (cookie-based discoverable passkey sign-in) is
BLOCKED by an upstream API defect.** AC-34 hardware/synced-authenticator and
protected-object recovery qualification was **NOT RUN**. A0–A3 remains passing.

## 1. Revisions and environment

| Item | Value |
|---|---|
| Auth UI starting commit | `4473dc9fbd3b3ac21901e3a76dce178e008b90ea` (committed A0–A3 candidate) |
| Auth UI working tree | Uncommitted A4 changes; no commit/push/deploy performed |
| API | `melodee-api` commit `480eb9e0082e0fde6e2a4a0942cca86600f2905e`, OpenAPI `3.1.0`, contract `1.6.2` |
| Contract artifact | SHA-256 `78db671ecada66155acf852872eedf872b0985bb7681ebab0d0c4edfb9d5bea1`, 211,898 bytes; byte-identical to the A0–A3 `de68d90` pin |
| WebAuthn library | `passkey-auth 0.3.2` (API-side dependency) |
| CLI (A0–A3 regression) | `b3cfcc05953e8f17f0c63047078d20c903703f38` |
| Node / npm | `22.23.1` / `10.9.8`, lockfile v3 |
| Browser | Chromium for Testing `159.0.8154.6`, Playwright `1.65.1`; CDP virtual authenticator |
| Stack | disposable PostgreSQL 18, Mailpit, nginx 1.29.8 HTTPS, trusted disposable test CA |
| RP configuration | `MELODEE_WEBAUTHN_RP_ID=localhost`, `MELODEE_WEBAUTHN_ORIGIN=https://localhost:<port>`, `MELODEE_WEBAUTHN_RP_NAME="Melodee Integration"` |

Uncommitted sibling API work was not used. The harness exports the committed
`480eb9e` API tree with `git archive` and builds it with `cargo build --release
--locked`.

## 2. Contract reconciliation

The pinned 1.6.2 artifact publishes eight passkey operations. Most request and
response bodies are generic or undocumented, so actual shapes were read from the
committed API source and validated narrowly at runtime; no route, field or
cookie was invented.

| Operation | Actual behavior verified from source / live |
|---|---|
| `GET /passkeys/sign-in/start` | Public GET; returns an `AuthenticationChallenge` and sets `melodee_passkey_flow` (HttpOnly, SameSite=Lax, path-scoped, 5 min). |
| `POST /passkeys/sign-in/finish` | Public POST with flow cookie; verifies the assertion and returns `Session {token,expiresAtMillis,accountId}`. **No session/CSRF cookies are set.** |
| `POST /passkeys/register/start` | Interactive cookie + CSRF + recent auth; returns `RegistrationChallenge`. |
| `POST /passkeys/register/finish` | Interactive cookie + CSRF + recent auth + writable storage volume; returns `RegistrationResult`. |
| `POST /passkeys/authenticate/start` | Interactive cookie + CSRF + recent auth; 409 `no_passkeys` when none; returns challenge. |
| `POST /passkeys/authenticate/finish` | Interactive cookie + CSRF + recent auth; returns `AuthenticationResult`; does not refresh session freshness. |
| `GET /passkeys` | Interactive cookie; returns `PasskeyDto[]` including `objectId`/`credentialId`. |
| `DELETE /passkeys/{id}` | Interactive cookie + CSRF + recent auth; 204 or 409 `last_usable_path`; ownership enforced. |

Binary fields are strict/lenient base64url per `passkey-auth 0.3.2`. The browser
converts challenge, user handle and credential IDs to `ArrayBuffer` only for the
native WebAuthn call, and converts responses back to the API's base64url JSON.
All signature, origin, RP, challenge and credential verification stays in the
API; no cryptography is implemented in the UI.

The exact inventory and gaps are in
[`contracts/openapi/README.md`](../../contracts/openapi/README.md#passkey-operations-observed-in-162).

## 3. Upstream passkey gaps

| ID | Impact | Required API-owner action |
|---|---|---|
| **PG-01** | `src/http/api/passkeys.rs::sign_in_finish` constructs `google::SignInDto {token,...}` and returns `Json(...)`; unlike magic-link `confirm`, it never calls `SessionCookies::new` or emits `Set-Cookie`. The API test consumes `signed_in["token"]` as a bearer. Browser cookie-only authentication is therefore impossible without persisting that bearer, which the UI prohibits. **Blocks AC-31.** | Set `SessionCookies` on `sign-in/finish`, return a cookie-only response, and remove the browser bearer from the contract. |
| PG-02 | Passkey request/response/error schemas are largely absent from OpenAPI. | Publish exact schemas and statuses. |
| PG-03 | No label, creation date or last-used metadata in `PasskeyDto`. | Add optional metadata or confirm intentional absence. |
| PG-04 | `authenticate/start` requires recent auth and finish does not refresh session freshness. | Provide a real passkey step-up ceremony; otherwise document passkeys as non-step-up. |
| PG-05 | `GET /passkeys` exposes opaque `objectId` and `credentialId`. | Remove protected-object identifiers from the browser DTO. |
| PG-06 | Enrollment finish requires a writable storage volume (503 otherwise). | Document operator prerequisite/capability. |
| PG-07 | RP/origin configuration has no discovery/capability signal. | Document configuration and provide a capability signal if expected. |
| PG-08 | One-time flow cookie is not cleared after finish. | Clear it after consumption. |

## 4. Implementation

### Routes and safe continuation

- `/auth/account/passkeys`: minimal authenticated account-security surface for
  passkey list, enrollment and removal. It is not a full A6 account page.
- Safe continuation now allows exactly `/auth/device` and
  `/auth/account/passkeys`; hostile, encoded, external and query-bearing paths
  remain rejected.
- Login preserves magic-link authentication and adds a clear, **disabled**
  “Sign in with a passkey” option with truthful unavailability text. It does not
  call the bearer-returning sign-in finish.

### Enrollment

- Explicit “Add a passkey” action; no automatic ceremony.
- `register/start` is called only on the click; response challenge is decoded
  and passed to native `navigator.credentials.create`.
- Responses are base64url-serialized and submitted to `register/finish`.
- Success is shown only after the API returns 200; then the list is refetched.
- Handles recent-auth 403, unsupported WebAuthn, missing/cancelled authenticator,
  ceremony expiry/409, duplicate/conflict, 422 verification failure and 503
  WebAuthn-not-enabled.
- A Cancel control aborts the WebAuthn prompt (`AbortController`), with no
  success claim.
- The API's required writable protected-object volume is provisioned only in the
  disposable harness; no binary credential object is stored in PostgreSQL by the
  UI.

### Management

- Lists real API data: passkey index, transport, backup state and authenticator
  counter. `objectId` and `credentialId` are validated but never rendered.
- Explicit two-step removal confirmation; success only after 204.
- 409 `last_usable_path` and 403 `reauthentication_required` are distinct.
- Cross-account attempts are delegated to API ownership checks and were verified
  to return 404 for another account's passkey.
- Labels, creation dates and last-use times are not published by the API; the UI
  says so rather than inventing them.

### Sign-in and step-up

- Discoverable passkey **sign-in is not implemented** because PG-01 blocks the
  cookie-only requirement. The login option is visibly unavailable and explains
  that email remains the sign-in method.
- Passkey-specific step-up is not implemented because PG-04 does not provide a
  freshness update. Sensitive passkey changes use the existing explicit
  magic-link reauthentication path; no automatic approval or escalation occurs.

## 5. Verification

### Fast gate

```sh
npm run gate
```

**PASS, 21.5 s** on the owner host. 71 tests in 9 files; format, lint, strict
TypeScript, contract drift, secret scan (88 repository text files), offline
dependency review and production build passed. The A0–A3 recorded gate was 54
tests / 19.5 s; A4 adds 17 fast tests. Gate wall time varies with warm caches.

### Real A4 harness

```sh
bash tests/integration/run.sh
```

**PASS**: 2 Playwright tests, 29.4 s total; the A4 test completed in 3.0 s.
[`A4-LIVE-REPORT.json`](A4-LIVE-REPORT.json) records 19 checks with
`result: PASS_WITH_BLOCKED_AC31`. The existing A0–A3 test still passed all 24
checks in the same run (25.0 s).

Live A4 checks include:

- Real cookie session from magic-link sign-in; empty passkey list.
- Real server-issued registration challenge with Chromium virtual authenticator.
- Registration finish 200; list shows server data without protected IDs.
- Registration finish replay 409 after ceremony consumption.
- Real assertion finish 200; same finish replay 409.
- Tampered signature rejected 422.
- Tampered `clientDataJSON` origin rejected 422.
- Browser rejects foreign RP ID with `SecurityError`.
- Prompt cancellation handled without a passkey or success claim.
- Stale session refused for revocation; re-sign-in via magic link restores
  recent-auth capability.
- Second account sees an empty list and gets 404 when deleting the first
  account's passkey; an expired second-account session gets 401.
- Last usable path returns 409 and leaves the credential intact.
- Explicit revocation returns 204; no passkey remains for a later assertion
  (409 `no_passkeys`).
- Served contract still documents `Session` bearer for passkey sign-in; UI
  exposes the option as unavailable.
- Browser logout revokes the cookie session used for management.
- No credential/object/user-handle value in browser storage or nginx/API logs.
- Axe found no serious/critical issues on the passkey page.

### Qualification boundary

This is **virtual-authenticator qualification only**. No physical security key,
platform biometric, synchronized passkey provider, Android/iOS device, hardware
recovery, or authenticator replacement/restore was tested. AC-34 is **NOT RUN**;
no “hardware passkey” claim is made.

## 6. Acceptance status (A4)

| Criterion | Status | Evidence |
|---|---|---|
| **AC-31** — discoverable passkey sign-in uses actual server challenge and cookie session; cancellation/invalid proof fail. | **BLOCKED** | Real WebAuthn challenge/assertion mechanics were exercised for recent-auth assertions, cancellation and negative proofs, and the browser rejected a foreign RP. But `POST /passkeys/sign-in/finish` returns a bare `Session` bearer and sets no session/CSRF cookie (PG-01). The UI does not implement a bearer path; sign-in is visibly unavailable. Dependent claims withheld. |
| **AC-32** — registration/step-up require fresh authorized session, deliberate action and valid server ceremony; no replay. | **PASS** (registration/replay/freshness); passkey step-up is **BLOCKED** by PG-04, so recent-auth uses magic link | Live registration, replay 409, invalid proof 422, stale-session 403, explicit magic-link re-auth. |
| **AC-33** — list/revoke own passkeys, last usable path protected, races handled by API. | **PASS** | Live list, cross-account 404, last-path 409, explicit 204 revocation, empty-list assertion refusal. Labels/dates/last use unavailable (PG-03) and not invented. |
| **AC-34** — actual supported authenticators/browsers and protected-object recovery; no biometric storage. | **NOT RUN** | Virtual authenticator only; hardware, synced-provider, protected-object recovery and restore were not exercised. No biometric data is stored by the UI or API protocol. |

## 7. Security and regression

- A0–A3 remains green: same-origin cookies, CSRF/origin checks, CSP/no-store,
  explicit device consent, no automatic approval, safe continuation, log hygiene.
- Passkey browser requests use relative same-origin `/api/v1/...` paths with
  `credentials: include`, CSRF headers on mutations, no redirects, no retries.
- No session bearer is read, stored or logged by the UI. The passkey sign-in
  bearer response is never called by the application.
- No WebAuthn credential secrets, user handles, challenges or protected objects
  are placed in local/session/IndexedDB, URLs or logs.
- The only new dependency is none: the app uses native WebAuthn APIs and
  existing Zod/React stack. The API uses `passkey-auth 0.3.2`.
- The API remains the only verifier and credential/object owner; the UI performs
  only base64url conversion and native browser calls.

## 8. Remaining dependencies and A5 readiness

1. **PG-01 (blocking AC-31):** API must set HttpOnly session/CSRF cookies on
   passkey sign-in finish and stop returning a browser bearer.
2. **PG-04:** API should provide passkey step-up freshness if passkeys are to be
   a reauthentication method.
3. **PG-02/PG-03/PG-05/PG-08:** publish schemas/metadata, remove protected-object
   IDs, clear flow cookies.
4. **Hardware/protected-object recovery:** AC-34 remains a separate qualification
   with real authenticators and restore/recovery evidence.
5. **Independent security review:** still required before production/public use.

A5 Google can proceed independently using its actual published callback/session
contract, but the same cookie-only session requirement must be checked. Do not
deploy this tree without owner authorization.
