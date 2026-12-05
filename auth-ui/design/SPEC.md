# Melodee Auth UI — technical specification

**Status:** implemented details for API contract `1.0.1` (the authentication
surface is unchanged from the `1.0.0` baseline). Authoritative upstream:
`melodee-api/design/architecture/06-auth-and-security.md`, ADR-0010/ADR-0015/ADR-0016 and
the tagged OpenAPI artifact. [`contracts/API-BASELINE.md`](../contracts/API-BASELINE.md)
records observed behavior and gaps; nothing described here invents API behavior.

## 1. Boundaries

```
Browser ── HTTPS same origin ── reverse proxy ─┬─ static Auth UI
                                              ├─ /api/v1/* → melodee-api
                                              ├─ compatibility paths → melodee-api
                                              └─ /healthz → melodee-api
Native client ── device grant / bearer ─────── melodee-api
                                                └─ PostgreSQL, SMTP, protected-object volume
```

Separate source/build/release/deployment; API headless. Browser handles
presentation and deliberate actions, not grants, permissions or credential
verification. The same-origin front door proxies API and compatibility paths
before SPA fallback; unknown API paths never render HTML. Production is HTTPS;
loopback HTTP is a local-development exception only. No CORS fallback.

## 2. Application structure

```
src/
  app/               router, shell, providers, theme, version reporting
  routes/            login, confirm, recovery, bootstrap, contact verify,
                     device, account overview/contacts/identities/passkeys/
                     sessions/automation/compatibility
  features/
    auth/            messages, one-time token capture, sign-out
    capabilities/    public capability + public contract discovery
    session/         in-memory session state, single-flight refresh, authorized loader
    step-up/         reusable recent-auth dialog (passkey or email)
    passkeys/        WebAuthn encoding, errors
    google/          Google Identity Services loader for explicit linking
    device/          consent state machine and scope catalog
  api/               generated types, typed transport, Zod validators, endpoint modules
  components/        feedback, account layout
  test/              deterministic API doubles and render helpers
contracts/openapi/   exact vendored artifact + provenance
tests/integration/   real browser/API/DB/SMTP/HTTPS/Google-fixture suite
```

React + strict TypeScript + Vite + Mantine + React Router v7. Browser network
requests are centralized in a typed client and limited to relative `/api/v1/`
URLs with `credentials: include`, `redirect: error`, no-store and no-referrer.
Non-idempotent mutations never silently retry. A `401` triggers at most one
cookie refresh, single-flight across tabs; a second `401` is re-authentication.

## 3. Routes and state

| Route | Behavior |
|---|---|
| `/auth/login` | Capability-driven magic link, discoverable passkey, Google, recovery and pending bootstrap; safe continuation. |
| `/auth/magic-links/confirm` | Explicit confirm; token removed from URL; no render/prefetch consumption. |
| `/auth/recovery` | Neutral recovery request. |
| `/auth/recovery/confirm` | Explicit confirm with all-session invalidation warning. |
| `/auth/contacts/verify` | Explicit contact verification. |
| `/auth/bootstrap` | One-time operator challenge for a pending installation; clear setup guidance for an uninitialized installation; no open registration; returns to the intended `/admin/…` page when supplied. |
| `/auth/device` | Code entry, verified review, immutable consent, approve/deny. |
| `/auth/account` | Overview of real contacts/passkeys/identities/sessions. |
| `/auth/account/contacts` | Contact list, enrollment, verification resend. |
| `/auth/account/identities` | Linked identities, Google link/unlink. |
| `/auth/account/passkeys` | Passkey inventory, labels, enrollment, step-up, revocation. |
| `/auth/account/sessions` | Session inventory, current marker, revoke one/all others. |
| `/auth/account/automation` | Scoped credential list/create/reveal/revoke. |
| `/auth/account/compatibility` | OpenSubsonic/Jellyfin credential list/create/reveal/revoke. |

Unknown routes yield a deliberate not-found page. Safe continuation uses an exact
local allowlist for account/device routes, plus documented same-origin Admin UI
route families under `/admin/`. Admin continuations may carry functional query
state (`q`, `cursor`, `limit`, `action`, `state`, tab/filter keys) but tracking,
unknown and secret-looking parameters are removed. Absolute, scheme-relative,
encoded-external, fragment, traversal, overlong and non-allowlisted forms are
rejected. A cross-application `/admin/…` destination is followed with a document
navigation, not the Auth UI router. No credential is placed in navigation state;
one-time tokens live in module memory only.

## 4. Browser session

* The API selects browser vs native response shape from `Origin`/`Sec-Fetch-*`.
  Browser sign-in responses set HttpOnly session and CSRF cookies and contain no
  reusable credential.
* The UI never reads a bearer from a response. It stores only non-secret session
  metadata (`accountId`, `rotateAtMillis`, `sessionExpiresAtMillis`) in memory for
  refresh scheduling and UI state.
* `POST /api/v1/auth/refresh` with no body rotates cookies. The UI refreshes
  proactively shortly before rotation, and on `401` once with cross-tab Web Locks.
  Cookie refresh requires the configured Origin.
* Logout is confirmed by the API (`204`); network failure is not reported as
  success. An already-invalid session is described truthfully.
* A `403 reauthentication_required` opens the step-up dialog. Passkey step-up
  refreshes freshness and the UI retries the original action; email step-up
  redirects to explicit sign-in. No automatic approval.

## 5. Device consent state machine

```
entry -> lookupPending -> reviewed(snapshot) -> decisionPending -> approved/denied
                     |-> needsSignIn / needsStepUp / deniedAccess / notFound / error
reviewed -> entry on code edit, new lookup, stale session, expiry, mismatch
```

The reviewed snapshot binds the normalized code, account, client, exact scopes,
expiry and request generation. Editing the code, relooking up, expiry, a stale
response or a session change invalidates consent. Unknown scopes block approval.
Denial needs no consent. Success is reported only after the API confirms it;
ambiguous transport failure gets distinct guidance. The API owns atomic binding
and transaction semantics.

## 6. Security and privacy

* API cookies: HttpOnly session, readable CSRF token, Secure on HTTPS,
  SameSite=Lax. The UI echoes `X-CSRF-Token` and relies on the API's Origin
  check. It never decodes or verifies tokens.
* CSP: `default-src 'self'`, no `unsafe-eval`, `frame-ancestors 'none'`; Mantine
  inline styles only; documented Google GIS origins only for explicit linking.
  `X-Frame-Options: DENY`, no-referrer, nosniff, narrow Permissions Policy and
  COOP `same-origin-allow-popups` are actual headers.
* No analytics, third-party fonts/CDNs/images, service worker or external
  content on auth pages (except the explicit Google linking script).
* No request-body/token/query logging. nginx logs `$uri`, not `$request_uri`.
* Safe text rendering; no untrusted HTML; no client clock or UI hiding as
  authorization.
* One-time automation/compatibility secrets live only in the reveal dialog's
  component state and are cleared when it closes or the page unmounts. Never in
  storage, a URL, logs or telemetry.
* Google linking uses a server nonce and verified ID token; no email-based
  linking. Browser sign-in is cookie-only via the API callback.
* Recovery/bootstrap are explicit, single-use and server-owned; no HTTP
  open-registration path. Recovery message states family-wide invalidation.
* Passkeys use native WebAuthn and server ceremonies; no client crypto or
  credential storage. The UI never renders protected-object/user-handle values.

## 7. Interaction and accessibility

Small responsive standalone shell on the official Melodee Operations palette,
using the authorized circular badge asset; light/dark/system theme, visible
focus, labelled inputs, keyboard submission, live status/errors, non-colour-only
status and accessible confirmation dialogs. Inline links are underlined,
light-variant controls use AA-contrast text, and axe checks cover every principal
page at desktop and mobile widths. The sign-in page presents only API-enabled
methods and gives a pending installation a prominent setup entry.

## 8. Delivery and quality

Node/npm are pinned; `npm ci` is reproducible. The ordinary gate runs
format/lint/strict typecheck/contract drift/CalVer/secret/privacy/license/
dependency review/unit tests/build. Contract drift checks the exact digest,
surface, required operations/schemas and generated bindings. The separate
disposable suite builds API revision `0267c458` (contract `1.0.1`; no `v1.0.1`
tag) from an archive, provisions via the operator
bootstrap command, starts PostgreSQL/Mailpit/Google fixture/API/HTTPS nginx,
drives Chromium and publishes sanitized JSON evidence. Independent security
review and owner release approval remain external gates.
