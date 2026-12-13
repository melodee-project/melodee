# Internal security review — Melodee Auth UI 2026.11.0-rc.0

> **Historical document.** This records the `2026.11.0-rc.0` / API
> `1.0.0`–`1.0.1` qualification. The current application is `2026.12.0`
> (`initial-release`, `not-published`) on API contract `1.7.0`; live
> re-qualification against `1.7.0` is pending. Do not read the version or
> contract statements below as current claims.

**This is a self-review by the implementing agent. It is not independent
security approval.** An independent review is still required before public or
production use (AC-50).

## Scope and method

Reviewed the uncommitted A4–A10 completion tree based on Auth UI `de87727`
against API tag `v1.0.0` / commit
`f77dba9ea1b85bece26cb72b19088f3f41087371`, contract `1.0.0`, artifact SHA-256
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`.

Method: source review of the UI, API source read-only for actual behavior,
contract review, automated fast/negative tests, disposable real API/PostgreSQL/
Mailpit/HTTPS-nginx/Chromium integration, static checks, secret/log scans and
container/header verification. No production data, real provider credential or
public hostname was used.

## Assets and trust boundaries

* Session credential: API-owned HttpOnly cookie; never JavaScript-readable.
* CSRF credential: readable same-origin cookie, echoed in `X-CSRF-Token`.
* One-time secrets: magic-link/recovery/contact tokens, device codes, bootstrap
  challenge, automation and compatibility secrets.
* Identity data: contacts, linked identities, passkey metadata, sessions.
* Provider boundary: Google authorization-code flow and GIS ID-token linking.
* Deployment boundary: static UI + same-origin nginx; API owns identity,
  authorization and persistence.

## Threat model and controls

| Threat | Control | Verification | Residual |
|---|---|---|---|
| XSS steals a reusable credential | Session is HttpOnly; no bearer/refresh credential in JS storage, DOM state, URLs or logs. | Live storage/log scans; unit tests; response schemas reject/ignore token fields. | XSS can still act as the user in-session; CSP and same-origin script policy limit injection. No third-party scripts except explicit GIS. |
| CSRF | `X-CSRF-Token` from readable cookie plus API Origin check; no cross-origin credentialed fallback. | Missing CSRF and foreign Origin both 403 live. | A proxy that strips Origin downgrades the API to native shape; deployment docs forbid it. |
| Session replay/rotation race | API rotates cookie and detects replay; UI refreshes once and uses Web Locks for cross-tab single-flight. | Two-tab race avoided by design; refresh negatives live. | A stolen old cookie used concurrently can revoke the family (API behavior). |
| Open redirect / hostile continuation | Exact allowlist of local account/device paths; reject query/fragment/encoded/external/traversal. | Unit + live hostile continuation. | None found. |
| Automatic sign-in or consent | Explicit button confirmation; no render/prefetch consumption; immutable reviewed snapshot; consent reset on change/expiry. | Unit + live prefetch/replay/stale/consent tests. | None found. |
| One-time secret retention | Token stripped from URL; module memory only. Automation/compatibility secrets only in reveal dialog state, cleared on close/unmount; no URL/storage/telemetry. | Unit + live storage/log checks. | Clipboard copy is outside browser control; UI advises secret-manager storage. |
| Passkey phishing/foreign RP | API verifies origin/RP/challenge/signature; browser rejects foreign RP ID; UI never verifies crypto or stores credentials. | Virtual-authenticator registration/assertion, foreign RP, tampered signature/origin, replay, step-up, last path. | Physical/synced authenticators and protected-object recovery unqualified. |
| Device-code phishing | Review binds account/client/scopes/expiry/instance; unknown scopes block; explicit consent; denial possible; API rate-limits. | Live review/denial/rate-limit/expiry/cross-account. | A user can still approve a code they were tricked into entering; UI warning and review reduce risk. |
| Google identity confusion/email merge | API verifies signature/issuer/audience/nonce and looks up issuer+subject; no email merge; explicit link/unlink; conflict shown. | Controlled OIDC fixture sign-in/link/conflict/cancel. | Live Google configuration/policy/outage unqualified. |
| Provider callback error leaves JSON | No session is issued on provider cancellation; UI documents return to login. | Live cancellation: no session cookie; callback JSON. | UX gap recorded upstream; not a credential exposure. |
| Recovery/ bootstrap abuse | Neutral recovery request; one-time links; all-session invalidation; bootstrap requires local console challenge and 409 after completion; no open registration. | Live recovery/replay/session invalidation and bootstrap/replay. | Operator `--reset` is local root-equivalent by design; provider/SMTP outage rehearsal external. |
| Secret leakage in logs/reports | nginx logs `$uri`; no request bodies; sanitized JSON evidence; no traces/screenshots. | Live scans for tokens/codes/email/bearer. | Operator must not add a query-string log format or request-body logging. |
| Cache/framing/content-type attacks | `no-store`, CSP `frame-ancestors 'none'`, `X-Frame-Options DENY`, nosniff, no-referrer, JSON API 404/no SPA fallback. | Live headers/route/container checks. | HSTS intentionally left to site-wide policy. |

## Findings

| ID | Severity | Finding | Disposition |
|---|---|---|---|
| SR-01 | Medium | Browser Google linking loads Google Identity Services from `accounts.google.com` and allows documented GIS script/frame/connect/image origins in CSP. A compromised or malicious Google script is outside the app's trust boundary. | Accepted residual for the optional feature. Script loads only on an explicit link action; CSP is limited to documented Google origins; no client secret; COOP allows only a restricted opener. Live Google and CSP review remain external. |
| SR-02 | Low | The public Google client ID is configured in both the API and a UI build argument. Drift would make linking fail, not weaken security. | Documented; no secret exposed; failure is explicit. |
| SR-03 | Low | Mantine requires `style-src 'unsafe-inline'`. | Reviewed: no `unsafe-eval`, no inline script allowed; scripts remain `'self'` plus GIS. |
| SR-04 | Low | An unknown authenticated API route returns an empty 404, not the JSON error envelope. | UI never renders SPA HTML for `/api/`; gap recorded upstream. |
| SR-05 | Low | Session revocation endpoints do not require recent authentication. | API-owned policy; UI displays results and does not fabricate a stronger client check. Recorded upstream. |
| SR-06 | Info | Google provider cancellation/error leaves the API callback JSON page visible. | No session is created; UI documents manual return. Recorded upstream. |
| SR-07 | Info | Cross-tab cookie refresh could race the one-time credential. | Mitigated with the Web Locks API and in-tab single-flight; API replay detection remains the backstop. |
| SR-08 | Info | Revealed automation/compatibility secrets are rendered in a modal input for copying. | Component state only; cleared on close/unmount; no storage/URL/log; copy is user-initiated. |
| SR-09 | Info | No authorized official logo asset; text branding used. | No external images; owner dependency recorded. |
| SR-10 | Info | This review is self-assessment only. | Independent review and owner approval remain AC-50/AC-53. |

No high or critical findings were identified by this internal review. The
absence of a finding is not independent assurance.

## Security-positive verification

* Fast gate: format, lint, strict TypeScript, contract drift, CalVer, secret
  scan, production license review, dependency review, unit tests and build.
* Live: cookie attributes, missing CSRF, foreign Origin, foreign-origin refresh,
  replay of magic/recovery/passkey ceremonies, stale recent auth, last-path
  protection, cross-account passkey denial, device rate limiting, denied device,
  expired device, safe continuation, unknown API route, CSP/headers and
  container labels.
* Storage/log inspection: no session credential, token, code or email in browser
  storage, nginx logs or API logs; no IndexedDB; no service worker.
* Accessibility: axe serious/critical zero across principal pages, with
  light-variant contrast and inline-link underline fixes.

## Limitations

* Chromium 159 only; no Firefox/Safari/mobile/screen-reader qualification.
* Virtual authenticator only; no hardware/synced passkey or protected-object
  recovery.
* Controlled Google fixture only; no live Google.
* No production TLS/DNS/proxy/backup/restore rehearsal.
* No independent reviewer or owner approval.
