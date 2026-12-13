# Melodee Auth UI — product requirements

**Design revision:** 2026-11-30 (America/Chicago). **Status:** implementation
candidate against API `1.7.0`; A0–A10 implemented with automated disposable live
evidence recorded against `1.0.0`/`1.0.1`. Application CalVer `2026.12.0`
(`initial-release`, `not-published`); not production-qualified and not
independently reviewed.

## Purpose

Provide a small, welcoming, separately deployed authentication and account
experience for ordinary listeners and administrators. Identity is independent of
a particular login method and stable across credential changes. Melodee remains
self-hostable without a mandatory external identity platform. The API owns
authentication, authorization, account state, credential verification and
security policy; the Auth UI owns interaction and presentation.

## Users and journeys

* **CLI/device operator:** starts login on desktop or SSH, opens the exact
  server-provided URI on a trusted browser, signs in, reviews the code, instance,
  client, account and permissions, explicitly consents, approves or denies, then
  verifies access in the terminal.
* **Listener:** signs in with an available method, manages verified contacts,
  linked identities, passkeys and sessions, and keeps favorites/playlists/
  listening identity.
* **Administrator:** uses the same account UI; administrative capability remains
  server-granted. No Admin UI surfaces are implemented here.
* **Unattended script owner:** inspects, issues and revokes least-privilege
  expiring automation credentials; these are distinct from interactive sessions.
* **Operator:** configures HTTPS, know which methods are enabled, provision a
  fresh installation with a one-time local bootstrap, and has safe diagnostics
  and recovery.

## P0 first vertical slice (A0–A3) — implemented

| ID | Requirement | Status |
|---|---|---|
| AUTH-001 | Preserve source, reproducible build, contract pinning, gates, independent packaging. | Implemented, verified |
| AUTH-002 | Same-origin responsive, keyboard-accessible Melodee branding; official logo only if supplied. | Implemented; neutral text branding |
| AUTH-003 | Neutral magic-link request; loading/delivery/rate-limit/cancel UX without enumeration. | Implemented, live verified |
| AUTH-004 | No automatic link consumption; explicit confirmation, expiry, single use, safe navigation. | Implemented, live verified |
| AUTH-005 | API-owned cookie session, CSRF/origin, truthful sign-out and expiry. | Implemented, live verified |
| AUTH-006 | Manual device code entry and exact account/client/scopes/expiry/instance review. | Implemented, live verified |
| AUTH-007 | Explicit consent bound to reviewed data; scope explanations; deny/expire/retry safely. | Implemented, live verified |
| AUTH-008 | Safe resumption/clear re-entry; no open redirects or auto-approval. | Implemented, live verified |
| AUTH-009 | Real API/DB/SMTP/HTTPS/browser/native-client vertical proof. | Implemented, live verified with deterministic client |
| AUTH-010 | Independent static/OCI build, deep links, headers, cache and operator docs. | Implemented, verified |

## Complete account surface (A4–A10) — implemented

| ID | Requirement | Status |
|---|---|---|
| AUTH-011 | Passkey sign-in/enrollment/list/label/remove, cancellation, RP/origin errors, recent auth, last-path protection. | Implemented, virtual-authenticator live verified; hardware/synced/recovery external |
| AUTH-012 | Optional Google sign-in and deliberate linking/unlinking; no email auto-link or privilege assignment. | Implemented with controlled OIDC fixture; live Google external |
| AUTH-013 | Account overview, contact verification, session listing/revocation, current session, method distinction. | Implemented, live verified |
| AUTH-014 | Automation credential metadata, scopes, expiry, one-time reveal/copy/revoke; no persistent secret; compatibility credentials. | Implemented, live verified |
| AUTH-015 | Recovery, invitation/enrollment and step-up as supported; no open registration or invented protocol. | Implemented recovery/bootstrap, live verified |
| AUTH-016 | Admin UI shares identity and checks permissions; native clients use documented flows; no token broker. | Auth UI boundary documented; sibling qualification external |
| AUTH-017 | Security, accessibility, performance, failure, deployment and real-provider/client matrix; independent review. | Automated coverage; independent review and live matrix external |

## Non-goals

No catalog editor, playback/streaming UI, global search, reporting dashboards,
separate identity microservice or database, direct API database access, custom
authentication cryptography, public open registration, generic identity-as-a-
service, automatic migration of legacy credentials/roles, or unsupported API
changes in this repository.

## Success measures

* All independently executable A0–A10 requirements implemented and covered by the
  fast gate plus a disposable real API/DB/SMTP/HTTPS/Chromium suite.
* Generated contract bindings, explicit API range/capabilities and CalVer release
  metadata with no publication or deployment.
* Every external limitation recorded with an owner/action; no mock-only claim of
  production or provider/client qualification.
