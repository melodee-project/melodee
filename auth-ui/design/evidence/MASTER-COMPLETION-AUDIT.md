# Master completion audit — Melodee Auth UI

> **Historical document.** This records the `2026.11.0-rc.0` / API
> `1.0.0`–`1.0.1` qualification. The current application is `2026.12.0`
> (`initial-release`, `not-published`) on API contract `1.7.0`; live
> re-qualification against `1.7.0` is pending. Do not read the version or
> contract statements below as current claims.

**Candidate:** `2026.11.0-rc.0` (CalVer release candidate, not published)
**API baseline:** tag `v1.0.0` → `f77dba9ea1b85bece26cb72b19088f3f41087371`,
contract `1.0.0`, artifact SHA-256
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`
**Auth UI base:** `de87727` plus the uncommitted A4–A10 completion diff
**Reviewed:** 2026-11-30 America/Chicago

This audit tracks implementation, automated verification and real-world
qualification separately. A passing fast gate is not production qualification.
This is a self-review; independent approval remains outstanding.

## 1. Baseline verification

| Check | Result |
|---|---|
| Annotated tag `v1.0.0` target | `f77dba9ea1b85bece26cb72b19088f3f41087371` (matches required commit) |
| Artifact digest | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` (matches) |
| Artifact bytes | 438,851 |
| OpenAPI / contract | `3.1.0` / `1.0.0` |
| URL major | `1` |
| Surface | 159 paths / 183 native operations / 76 administrative operations / 214 schemas |
| Vendored pin | Byte-identical; generated bindings from the same artifact |
| Sibling repositories | Read-only; never consumed from a dirty working tree |

The previous Auth UI pin was development-era `1.6.2`. The explicit transition is
recorded in `contracts/openapi/PROVENANCE.json`; there is no permanent downgrade
bypass. Application versioning is CalVer and independent of the API.

## 2. A0–A10 coverage

| Packet | Implementation | Automated verification | Real-world qualification |
|---|---|---|---|
| **A0 Foundation** | Strict TypeScript, React 19, Vite 7, Mantine 8, Router 7; modular routes/features; generated contract + runtime Zod adapters; deterministic lockfile; CI. | `npm run gate` (format, lint, typecheck, contract, version, secret, license, deps, unit, build). | Disposable host only; no production host. |
| **A1 Browser sign-in** | Capability-driven login; neutral magic link; explicit confirm; safe continuation; cookie-only session; refresh; CSRF/Origin; truthful sign-out. | Unit + live device/login; cookie attributes, prefetch non-consumption, replay, missing CSRF, foreign Origin, foreign-origin refresh. | Chromium only; SMTP capture via Mailpit. |
| **A2 Device consent** | Immutable snapshot; code-change invalidation; stale-response generation guard; scope catalog; expiry; recent-auth; denial; double-submit guard. | Unit reducer/scope tests + live review/denial/rate-limit/expiry. | Chromium + deterministic native client; real CLI joint test pending. |
| **A3 Vertical proof** | Real API/PostgreSQL/Mailpit/HTTPS nginx/Chromium; native device grant; least privilege; self-revocation; log/storage redaction. | Live suite A3: 17 checks, PASS. | Deterministic client, not the product CLI; CLI pin predates 1.0.0. |
| **A4 Passkeys** | Discoverable cookie sign-in; enrollment; labels; creation/last-used metadata; revocation; genuine step-up; cancellation; capability/protected-storage messaging; last-path protection. | Live suite A4: 11 checks, PASS; virtual authenticator. | Virtual authenticator only; AC-34 hardware/synced/recovery NOT RUN. |
| **A5 Google** | Capability-gated browser sign-in; nonce + ID-token linking; unlink; conflict policy; no email merge; cancellation handling. | Live suite A5: 5 checks, PASS with controlled OIDC/GIS fixtures. | Live Google NOT RUN. |
| **A6 Account security** | Contacts enrollment/verification; linked identities; session inventory/current marker; revoke one/all others; recent-auth prompts; last-path errors. | Live suite A6–A8: 9 checks (contacts, sessions, automation, compatibility, recovery). | Chromium only. |
| **A7 Automation/compatibility** | Scoped automation inventory/create/one-time reveal/revoke; expiry; least privilege; OpenSubsonic/Jellyfin credentials create/use/revoke; no persistence. | Live suite A6–A8: create/use/revoke + storage/log checks. | Real adapter ping; not every player client. |
| **A8 Recovery/bootstrap** | Neutral recovery request; explicit confirm; all-session invalidation; replay rejection; operator bootstrap consumed once; verified contact established. | Live recovery checks + A8 bootstrap suite: 5 checks, PASS. | Provider/SMTP outage rehearsal (AC-46) NOT RUN. |
| **A9 Ecosystem** | Same-origin browser identity; device/native boundaries; CLI/Admin/Android/MeloAmp integration documentation. | Device grant and same-origin reuse proven; contract/header checks. | CLI/Admin/Android/MeloAmp joint qualification NOT RUN. |
| **A10 Release** | Reproducible OCI/static image; CSP/headers; HTTPS nginx; compatibility proxy; cache policy; docs; dependency/license review; CalVer; version metadata/labels/scripts; container check; internal security review package. | Gate, live headers/route/a11y, container script, version/label checks. | Independent security review and owner release/deployment approval NOT RUN. |

## 3. Acceptance summary

The full register is [`../ACCEPTANCE.md`](../ACCEPTANCE.md).

* **PASS with automated evidence:** AC-01–AC-33, AC-36, AC-38–AC-45.
* **PARTIAL:** AC-35 (controlled provider PASS, live Google NOT RUN), AC-51
  (proxy/HTTPS PASS, backup/restore external), AC-52 (Chromium/axe PASS, other
  providers/platforms external).
* **NOT RUN:** AC-34 (hardware/synced passkeys/recovery), AC-37 (provider outage),
  AC-46 (operator outage rehearsal), AC-47 (Admin UI), AC-48/49 (Android/MeloAmp),
  AC-50 (independent review), AC-53 (owner release approval).

Live evidence totals: **6 Playwright suites / 6 passed / 54 recorded checks**.
The suites are A3 device, A4 passkeys, A5 Google, A6–A8 account, A8 bootstrap and
A10 security. Aggregate: [`A0-A10-LIVE-SUMMARY.json`](A0-A10-LIVE-SUMMARY.json).

## 4. Verification commands and results

| Command | Result |
|---|---|
| `npm ci` | PASS, deterministic lockfile v3 |
| `npm run format:check` | PASS |
| `npm run lint` | PASS |
| `npm run typecheck` | PASS (strict) |
| `npm run contract:check` | PASS (`1.0.0`, 183 operations, 40 required operations, 10 required schemas, surface 159/183/214) |
| `npm run version:check` | PASS (`2026.11.0-rc.0`, contract range, 12 capabilities, labels) |
| `npm run secrets:check` | PASS |
| `npm run licenses:check` | PASS (30 production packages, allowlisted licenses) |
| `npm run deps:check` | PASS |
| `npm test` | PASS: 18 files / 123 tests (5.7 s) |
| `npm run build` | PASS; emitted `dist/version.json` and hashed assets |
| `bash tests/integration/run.sh` | PASS: 6 tests / 54 checks, 32.4 s, against a fresh real API 1.0.0 stack |
| `bash scripts/verify-container.sh` | PASS: labels, HTTPS headers, version metadata (static OCI) |
| Served contract bytes/header/ETag | PASS live (`1.0.0`, `"openapi-1.0.0"`) |
| Axe serious/critical | 0 on principal pages at desktop and mobile widths |

The final ordinary gate was run after documentation formatting on the exact
candidate tree; the integration and container runs used the same application
build. No test was disabled, skipped, or weakened to obtain a pass. No test was disabled,
skipped, or weakened to obtain a pass; no mock was substituted for the live API
suite.

## 5. Security findings (internal review)

No high or critical issue was identified by the internal review. Details and
severities are in [`SECURITY-REVIEW.md`](SECURITY-REVIEW.md). Main residuals:

* **SR-01 Medium:** optional Google GIS external script/CSP allowance; explicit
  action only, documented Google origins, no secret, live Google/CSP review
  external.
* **SR-02/03 Low:** public client-ID duplication and Mantine `unsafe-inline`
  styles; no client secret, no inline script/`unsafe-eval`.
* **SR-04/05 Low:** unknown authenticated API route empty 404, and session
  revocation without recent-auth (API policy); recorded upstream.
* **SR-06–09 Info:** Google callback JSON on cancellation, cross-tab refresh race
  mitigated by Web Locks, one-time secrets in modal state, no official logo.
* **SR-10 Info:** self-review is not independent approval.

## 6. Upstream API defects / gaps

Exact source behavior was verified read-only; these require API-owner action.

1. **Undocumented account DTOs.** `GET /contacts`, `/identities`, `/sessions`
   publish only `200 Success` in OpenAPI. Reproduction: inspect
   `components.schemas` and the committed `contacts.rs`/`identities.rs`/
   `sessions.rs` DTOs. UI validates actual shapes at runtime. Required: publish
   response schemas.
2. **Google browser linking has no UI return path.** `GoogleSettings` has one
   `redirect_uri` used by both link and sign-in flows; the link callback returns
   JSON. Reproduction: `create_flow_for` uses the same redirect URI; `/callback`
   returns `Json<LinkedDto>`. UI uses nonce + ID-token linking instead. Required:
   separate redirect URIs or a same-origin return URL for linking.
3. **Google capability lacks the public client ID.** Reproduction: inspect
   `AuthCapabilitiesDto`/`GoogleCapability`. UI requires a build-time
   `VITE_GOOGLE_CLIENT_ID`. Required: publish the client ID in capability
   discovery or document the build-time pairing.
4. **Google callback errors are JSON.** Provider cancellation/unlinked identity
   leaves the API callback JSON visible. No session is issued. Required: a
   same-origin error return route if the UI is expected to own recovery.
5. **Unknown authenticated API route returns an empty 404**, not the JSON error
   envelope. Reproduction: authenticated `GET /api/v1/not-a-real-route`.
   Required: consistent error envelope.
6. **Session revocation does not require recent authentication.** Reproduction:
   `sessions::revoke`/`revoke_others` do not call `require_recent`. Required:
   document or enforce policy.
7. **CLI contract pin.** Observed `aaaeb46` declares `1.6.2` and
   `ensure_compatible` rejects a 1.0.0 server as older. The device wire flow is
   unchanged. Required: CLI adopts 1.0.0 and runs the joint suite.

## 7. Master file inventory

Major changes in the reviewed diff:

* contract adoption: `contracts/openapi/v1/openapi.json`,
  `contracts/openapi/PROVENANCE.json`, `src/api/schema.d.ts`,
  `scripts/check-contract.mjs`, `contracts/API-BASELINE.md`,
  `contracts/openapi/README.md`;
* application: `src/api/*`, `src/app/*`, `src/components/*`, `src/features/*`,
  `src/routes/*`, `src/styles.css`, `src/vite-env.d.ts`;
* packaging/release: `Dockerfile`, `deploy/nginx/*`, `VERSION`,
  `release-metadata.json`, `package.json`, `package-lock.json`, `vite.config.ts`,
  `scripts/check-version.mjs`, `scripts/check-licenses.mjs`,
  `scripts/release-build.sh`, `scripts/verify-container.sh`,
  `.github/workflows/release-verify.yml`;
* integration: `tests/integration/*` (device client, Google fixture, helpers and
  six specs), `playwright.config.ts`;
* design/docs: `design/*`, `docs/*`, `README.md`, `deploy/README.md`.

Historical A0–A3/A4 reports are marked as development-era evidence and retained.

## 8. Remaining genuine blockers

1. Independent security/privacy review and owner disposition of findings.
2. Live Google qualification (real client configuration/consent/outage).
3. Physical/synchronized authenticators and protected-object restore/recovery.
4. CLI 1.0.0 adoption and joint device-grant qualification.
5. Admin UI, Android and MeloAmp public-client/refresh qualification.
6. Provider/SMTP outage rehearsal and production backup/restore/TLS/DNS runbook.
7. Owner release/publication/deployment authorization.
8. Authorized official logo asset (or explicit acceptance of text branding).
9. Confirmation of redistribution terms for the proprietary vendored OpenAPI
   artifact.

## 9. Desired outcome and exact next action

**COMPLETE — AUTHORIZED AUTH UI IMPLEMENTATION VERIFIED; EXTERNAL QUALIFICATION
AND PUBLICATION PENDING.** All independent implementation and automated
verification work identified in this audit is complete.

**Exact next action:** hand [`INDEPENDENT-REVIEW-PACKAGE.md`](INDEPENDENT-REVIEW-PACKAGE.md)
to an independent reviewer for AC-50, then commission the live provider, hardware
and real-client qualification. Do not commit, tag, publish, deploy or claim
production qualification before the owner authorizes it.
