# Product, CLI, deployment and operational qualification

## Locally verified in this session

| Area | Evidence | Limit |
|---|---|---|
| API composed behavior | API gate 35/35 on disposable PostgreSQL 17; unit 263, database 84, API 92, ingest 27, security 8, media 6, soak 2, auth-failure-recovery 3, object ownership 3, integration 8, contract 8 | Synthetic media and controlled providers |
| Admin UI | `npm run gate` PASS: 110 unit/component tests, typecheck, lint, contract/version checks, production build | Browser automation not part of the component gate; a11y/browser runs are separate |
| Auth UI | `npm run gate` PASS: 239+ unit/component tests, typecheck, lint, cross-app contract, build | Live Google OIDC and physical authenticators unavailable |
| CLI | `python3 scripts/do-prechecks.py` PASS 17/17; live systemd-creds 2/2; clean-export live harness PASS (45 checks, compiled CLI binary); packaged container exercised against a real disposable API for status/contract/read/scope-denial and automation-only login | Full packaged-container 45-command matrix and hosted images remain external |
| Edge | Real nginx 1.29.2 container: 9/9 edge tests (routes, redirects, HSTS, request-id, redaction, rate limits) | Containerized nginx, synthetic upstreams |
| Distribution tests | 47/47 root tests, including edge and system configuration | No clean-host install from published digests |
| Backup/restore | Disposable PostgreSQL + storage round-trip PASS (29 rows, matching digests/media) | Same-host; off-host retrieval not exercised |
| Vulnerability reporting | `scripts/security-route.py check` PASS (enabled) | None; setting is owner-controlled |

## Accessibility (PROD-10)

The automated audit was re-executed against the final working tree on a composed
disposable stack: **27/27 checks, zero serious/critical axe findings** (axe,
focus, dialogs, Escape/focus restore, 320 px reflow, light/dark). Real-browser
boundary journeys additionally passed **27/27**, including storage permission
failure and recovery. No human screen-reader or OS high-contrast session was
performed; PROD-10 remains partially qualified and no WCAG/AT certification is
claimed.

## Providers (PROD-15, SEC-32)

Configuration parsing, allowlists, fail-closed validation and controlled provider
fixtures are covered. Live Telegram, SMTP and Google OIDC, and physical WebAuthn
authenticators, were not available. Controlled passkey enrollment/sign-in,
magic-link, recovery, device authorization, session refresh, logout/revocation
and account-disable behavior are covered by the API and browser suites.

## Installation, upgrade and release artifacts (PROD-13/PROD-14/PROD-19)

This session built four immutable local candidate images from the exact dirty
source snapshots, ran a fresh composed installation (40/40 checks, idempotent
storage registration, foreign-marker refusal, non-root permissions, readiness),
and performed a coherent backup plus restore into a different project with
matching listener state, media/artwork hashes and negative corruption checks.
See `r3-composed/`. Published multi-arch images, hosted digests, a genuinely
separate off-host restore and representative RTO/RPO remain external.

## Documentation and status (PROD-33/PROD-34)

API docs, component docs, version declarations and contract pins were updated
for the corrective working tree. `npm --prefix website run import:api` and
`import:components` regenerated the API reference and 41 component pages;
`npm --prefix website run build` and the output verifier pass (23 routes, API
1.1.0, 201 operations). `design/STATUS.md` describes the dirty, uncommitted
working tree truthfully and labels earlier sections historical. No clean,
committed or release-ready claim is made.
