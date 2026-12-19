---
title: "Authentication, authorization and the administration boundary"
sidebar_label: "Authentication"
slug: "/melodee-admin-ui/authentication/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.10</code>. License MIT. Status: release candidate 2026.12.10; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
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
| Authenticated but unauthorized | Standalone branded **Access restricted** page without administrative navigation.                                                           |
| API unavailable                | Standalone branded service-unavailable page with an explicit retry action.                                                                 |
| Session expired or revoked     | One bounded cookie refresh is attempted by the transport; if it fails, the boundary replaces the document with the Auth UI.                |

A fresh installation whose bootstrap is pending or uninitialized is sent to the
Auth UI installation-setup entry instead of the login form. The Admin UI never
accepts the one-time bootstrap challenge itself.

## Browser session

1. The operator navigates to a protected administration route.
2. The boundary establishes the anonymous/authenticated distinction from the
   API: public auth-capability discovery chooses the correct entry (bootstrap
   versus sign-in), and `GET /api/v1/capabilities` is read to confirm a browser
   session. A `401` triggers exactly one cookie refresh attempt; a second `401`
   is an anonymous session. Only then does the boundary make the single
   authenticated `GET /api/v1/auth/principal` read described below.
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

The API publishes the caller's effective authority at the authenticated
`GET /api/v1/auth/principal` operation. The boundary makes exactly one such read
before any page mounts. It never guesses authority from `403` responses on
administrative resource endpoints and makes no capability probes.

- `capabilities` is an arbitrary string array. Each known account capability is
  mapped to `granted` or `denied` in memory; unknown capability names are ignored
  rather than treated as a grant.
- Any granted capability authorizes the shell; capability-aware controls and
  page-level `403` states still distinguish the permitted subsets.
- A `status` other than `active`, or a non-`null` `automationScopes` credential,
  carries no interactive administration authority.
- `401` (after the single refresh) is anonymous. `403` is authenticated but not
  permitted: the standalone **Access restricted** page is shown and no
  administration data is loaded.
- A transport or server failure without a principal means authorization cannot be
  established: the service-unavailable page is shown. A failed read is never
  interpreted as a denial or as a grant.
- Results live only in memory and are revalidated on window focus/visibility
  after 30 seconds. They can also be rechecked from the Access restricted page,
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
- `403`: authenticated but not permitted. When the principal read is forbidden it
  means no administration access; on a page it means the account lacks that
  specific capability. Neither case enters a login loop or triggers a redirect.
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
