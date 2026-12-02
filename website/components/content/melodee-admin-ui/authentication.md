---
title: "Authentication, authorization and the administration boundary"
sidebar_label: "Authentication"
slug: "/melodee-admin-ui/authentication/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.11.0-rc.0</code>. License MIT. Status: release candidate; not published, deployed, production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

The administration UI is not an identity provider and does not render a sign-in
form, credential input, device-consent control or bootstrap secret. Interactive
sign-in, recovery, device consent, recent-auth step-up and first-installation
setup belong to the separately served Melodee Auth UI, backed by `melodee-api`.

## One application-level boundary

`src/app/AuthBoundary.tsx` wraps the entire administration router. No
administration layout, header, navigation, search, quick action, page or data
read is rendered until the API has confirmed **both** the browser session and
administrative authorization. The boundary is the only route-level gate; pages
do not implement their own authentication redirect.

| State                          | What the browser sees                                                                                                                      |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Session validation pending     | Minimal branded loading screen only.                                                                                                       |
| Unauthenticated                | Immediate document navigation to the dedicated Auth UI (`/auth/login?...`) with a validated same-origin continuation. No button, no shell. |
| Authenticated and authorized   | The administration application.                                                                                                            |
| Authenticated but unauthorized | Standalone branded Access Denied page without administrative navigation.                                                                   |
| API unavailable                | Standalone branded service-unavailable page with an explicit retry action.                                                                 |
| Session expired or revoked     | One bounded cookie refresh is attempted by the transport; if it fails, the boundary replaces the document with the Auth UI.                |

A fresh installation whose bootstrap is pending or uninitialized is sent to the
Auth UI installation-setup entry instead of the login form. The Admin UI never
accepts the one-time bootstrap challenge itself.

## Browser session

1. The operator navigates to a protected administration route.
2. The boundary verifies the API session with one authenticated
   `GET /api/v1/capabilities` read. A `401` triggers exactly one cookie refresh
   attempt; a second `401` is an anonymous session.
3. The API sets an HttpOnly, same-origin browser session cookie and a
   `melodee_csrf` cookie. No session token is returned to JavaScript.
4. Unsafe requests send `X-CSRF-Token` read from the non-HttpOnly
   `melodee_csrf` cookie. The API remains the authority for origin/CSRF checks.
5. Sign-out uses `POST /api/v1/auth/logout`, which revokes the browser session
   through the API. The boundary then replaces the document with the Auth UI;
   browser Back does not restore the administration shell.

No bearer token, refresh credential, magic-link secret, passkey object or
bootstrap challenge is written to local/session storage, IndexedDB, a URL, logs
or analytics.

## Administrative authorization

The pinned API publishes no endpoint that returns the caller's administrative
capabilities. The boundary therefore performs five bounded, read-only probes
(`job-controls`, one review, volumes, snapshots, one account) **before** any
page mounts. Only the HTTP status is consumed: every response body is cancelled
without parsing, so no protected payload enters application state. A `200`
proves a grant; `403` proves a denial; any other result is an unavailable check,
never a grant or a denial. `admin_providers` has no enforcing operation in
contract 1.0.1 and stays unknown.

- At least one granted capability authorizes the shell; capability-aware
  controls and page-level `403` states still distinguish the permitted subsets.
- All five denied means authenticated but unauthorized: the standalone Access
  Denied page is shown and no administration data is loaded.
- A transport or server failure without any grant means authorization cannot be
  established: the service-unavailable page is shown. A failed probe is never
  interpreted as a denial or as a grant.
- Results live only in memory and can be rechecked from the Access Denied page,
  the session menu or a page refresh.

The server remains the authorization boundary. A hidden or disabled control is
never treated as authorization.

## Safe continuation

The boundary builds the continuation from the current location:

- only administration route families (`/search`, `/library`, `/corrections`,
  `/ingest`, `/operations`, `/storage`, `/reports`, `/access`, `/integrations`,
  `/system`, `/settings`) and the root are accepted;
- external URLs, protocol-relative paths, backslashes, control characters,
  fragments, traversal, percent-encoded path segments and unknown routes are
  reduced to `/admin/`;
- functional query keys (`q`, `cursor`, `limit`, `action`, `state`, `tab`, ...)
  are preserved; tracking parameters such as `utm_source`, ad click ids and
  unknown/secret-looking keys are removed;
- the value is length-bounded and forwarded as `/admin/<path>?<sanitized query>`.

The Auth UI validates the same allowlist independently before storing it in
session storage. After sign-in, a cross-application destination is followed with
a document navigation, never the Auth UI router. `/auth/...` targets remain
inside the Auth UI.

## 401 versus 403

- `401` after the single refresh: the session is expired or revoked. The
  boundary redirects to the Auth UI with the sanitized current destination. The
  UI does not retry indefinitely and does not show a fake login form.
- `403`: authenticated but not permitted. During authorization probing it means
  no administration access; on a page it means the account lacks that specific
  capability. Neither case enters a login loop or triggers a redirect.
- `404`: missing record with a safe back action.
- `409/412`: revision conflict; re-read and compare, never auto-overwrite.
- `429`: respect the cooldown; mutations are never retried automatically.

## Verification requirements

Automated coverage must prove anonymous direct navigation and reloads on every
protected route, no shell or protected read before authorization, automatic
return to the intended route and query state, magic-link and passkey sign-in,
non-administrator denial, expired/revoked sessions, logout/Back behavior,
API-unavailable retry, invalid continuation rejection and light/dark rendering.
`tests/e2e/admin.spec.ts`, `tests/integration/admin-real-stack.spec.ts` and the
disposable local-installation browser flow are the required regression gates.
