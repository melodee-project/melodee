# ADR 0009 — Browser cookie sessions and native bearer sessions

**Status:** Accepted (implementation)
**Date:** 2026-11-30
**Supersedes:** none. Refines [ADR 0004](0004-native-authentication.md).

## Context

ADR 0004 established that Melodee owns authentication and stays headless: a
separately deployed Auth UI signs in, native clients (CLI, Android, Meloamp) hold
their own credentials, and every transport uses the same session engine.

The S3 implementation issued one response shape for interactive sign-in: an
opaque bearer token in JSON *and* `HttpOnly` session/CSRF cookies. The separate
Auth UI implementation (A4 report, `PG-01`) demonstrated the consequence: a
browser has no safe place for that bearer. Storing it in `localStorage` or
`sessionStorage` makes it readable by any XSS; keeping it only in memory loses it
on reload; and returning it in JSON at all means a script can exfiltrate a
long-lived credential. Return-once browser bearers are a defect, not a
convenience.

At the same time, native clients cannot use cookies: they need an opaque
credential to place in the platform keystore and present as `Authorization:
Bearer`.

## Decision

The server selects the response shape from request headers a page script cannot
forge, and never from a caller-supplied mode field:

| Signal | Client family | Response |
|---|---|---|
| `Origin`, `Sec-Fetch-Mode` or `Sec-Fetch-Site` present | Browser | `HttpOnly` session cookie + readable CSRF cookie; JSON body contains **no token** |
| none present | Native | Opaque bearer in JSON; **no** `Set-Cookie` |

Browsers attach `Origin` to every mutation (including same-origin `fetch`) and
`Sec-Fetch-*` to navigations. Page JavaScript cannot set or remove these
headers, so an injected script cannot ask for the native bearer shape.

Consequences for each flow:

* **Magic link, recovery, passkey discoverable sign-in, Google authorization-code
  callback, installation bootstrap** — shared session issuance helper
  (`src/http/api/session_issue.rs`); browser gets cookies only.
* **Google native sign-in** — the Android/Meloamp flow uses a one-time
  installation-level nonce plus a verified Google ID token, and receives a
  bearer. The provider token is never a Melodee credential and an unlinked
  identity never creates an account.
* **Refresh** — a browser presents the `HttpOnly` cookie with no request body and
  receives rotated cookies; a native client sends
  `{"refreshToken":"…"}` and receives `accessToken`. Cookie refresh requires the
  configured `Origin`; it is a public endpoint, so CSRF double-submit does not
  apply but origin checking does.
* **Logout** — clears both cookies; native clients revoke the token explicitly.

Session `expiresAtMillis` retains its legacy meaning per endpoint and is
supplemented by unambiguous `rotateAtMillis` and `sessionExpiresAtMillis`.
Native refresh keeps `accessToken` so existing CLI code does not silently break.

## Alternatives considered

* **Single bearer shape with an `Accept`/`client` request field.** Rejected: a
  script can set those, so it reintroduces the XSS exposure.
* **Cookie-only for everyone.** Rejected: native clients have no cookie jar
  contract and cannot persist `HttpOnly` cookies securely.
* **Separate `/browser` and `/native` endpoints for every flow.** Rejected:
  duplicates the route surface and invites drift; the header signal is
  unambiguous and testable.
* **Returning the bearer only to same-origin requests.** Rejected: same-origin
  XSS is exactly the threat.

## Verification

`tests/api_v1.rs` proves browser confirm/refresh/bootstrap/passkey responses
carry no token and set cookies, native responses carry a bearer and no cookies,
cookie refresh rejects a foreign `Origin`, and the session surfaced by either
path authorizes the same API. `tests/contract_api.rs` publishes the two shapes as
an unambiguous `oneOf` (`BrowserSession` with `additionalProperties: false`),
checks the mounted route table against the artifact in both directions, and
validates every authentication response against the published schema.

## Residual risk

Reverse-proxy misconfiguration (for example, stripping `Origin` before the API
sees it) would downgrade a browser to the native shape. The deployment guide
requires preserving these headers and serving both the API and the Auth UI from
the same origin; an independent security review must confirm the deployed
configuration.
