# Current state and handoff

As reviewed 2026-12-12 America/Chicago. No commit, push, tag, publish or deploy
was performed by this documentation pass. The application version is CalVer
`2026.12.0` (`initial-release`, `not-published`). The vendored contract is now
OpenAPI `1.7.0`, artifact SHA-256
`f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8` (799,548
bytes; 234 paths / 287 operations / 126 administrative / 363 schemas). The
generated bindings, `contract:check`, `version:check`, `typecheck` and the
ordinary gate pass.

**Qualification boundary:** the recorded live browser evidence was produced
against the `1.0.0`/`1.0.1` artifacts. Live re-qualification against `1.7.0` has
not run yet; it is the next executable step, not a claim. The `1.0.0`/`1.0.1`
rows below remain historical measurements. The CLI now vendors `1.7.0`; joint
CLI/device-grant qualification is no longer blocked by a development-era pin.

| Item | Status | Evidence / next action |
|---|---|---|
| Auth UI source | IMPLEMENTED / GATE PASS | TypeScript strict, React 19, Vite 7, Mantine 8, React Router 7; modular routes/features, runtime-validated API adapters, CalVer `2026.12.0` (`initial-release`, `not-published`). |
| Contract 1.7.0 | IMPLEMENTED / LIVE RE-QUALIFICATION PENDING | Vendored byte-for-byte from the consolidated repository artifact (`f7e61d55…`, 799,548 bytes); generated types; provenance; digest/surface/operation/schema drift checks. `1.0.0`/`1.0.1` were live-verified; the `1.7.0` browser suite and served bytes/header/ETag checks are pending a run. |
| A0 Foundation | IMPLEMENTED / VERIFIED | Deterministic `npm ci`; format/lint/typecheck/contract/version/secrets/licenses/deps/tests/build gate; CI. |
| A1 Browser sign-in | IMPLEMENTED / LIVE VERIFIED (Chromium) | Capability-driven methods, neutral magic-link request, explicit confirm, safe continuation, cookie-only session, CSRF/origin negatives, refresh, expiry and truthful logout. |
| A2 Device consent | IMPLEMENTED / LIVE VERIFIED (Chromium) | Immutable snapshot, stale-response guard, consent invalidation, scope catalog, expiry, denial, recent-auth step-up, double-submit guard. |
| A3 Vertical proof | IMPLEMENTED / LIVE VERIFIED with deterministic client | Real API/PostgreSQL/Mailpit/HTTPS nginx/Chromium; native device grant, approval, least privilege, denial, replay, rate limit and self-revocation. The observed CLI pin predates 1.0.0; joint CLI test pending. |
| A4 Passkeys | IMPLEMENTED / LIVE VERIFIED (virtual authenticator) | Discoverable cookie sign-in, enrollment, labels, creation/last-used metadata, revocation, genuine passkey step-up, cancellation, capability/protected-storage messaging and last-path protection. AC-34 hardware/synced/recovery remains NOT RUN. |
| A5 Google | IMPLEMENTED / LIVE VERIFIED with controlled fixture | Capability-gated browser sign-in, explicit nonce + ID-token linking, unlink, identity conflict, existing-account policy and provider cancellation. Live Google remains NOT RUN. |
| A6 Account security | IMPLEMENTED / LIVE VERIFIED | Contacts enrollment/verification, linked identities, session inventory, current-session distinction, single/all-other revocation, recent-auth prompts and last-path errors. |
| A7 Automation/compatibility | IMPLEMENTED / LIVE VERIFIED | Scoped automation list/create/one-time reveal/revoke with least privilege, expiry and real use; OpenSubsonic/Jellyfin credential create/use/revoke; no secret persistence or re-display. |
| A8 Recovery/bootstrap | IMPLEMENTED / LIVE VERIFIED | Neutral recovery request, explicit confirmation, all-session invalidation, replay rejection; console-issued one-time bootstrap consumed through the UI, verified contact established, replay rejected. AC-46 provider/SMTP outage rehearsal remains operator work. |
| A11 Admin boundary handoff | IMPLEMENTED / LIVE VERIFIED (real local stack) | Anonymous protection of every Admin UI route, immediate dedicated sign-in, magic-link and passkey return to the intended `/admin/…` route and query, non-administrator Access Denied, revoked session redirect, API-unavailable retry and pending-installation setup. Light/dark screenshots in `design/evidence/auth-boundary/`. |
| A9 Ecosystem | PARTIAL / BOUNDARY DOCUMENTED | Browser/device contract and same-origin reuse documented; deterministic native client proves the device grant. CLI 1.7.0 adoption, Admin UI, Android and MeloAmp qualification are external joint work. |
| A10 Release preparation | IMPLEMENTED / EXTERNAL REVIEW PENDING | Reproducible OCI/static image, CSP/security headers, HTTPS nginx example, cache policy, compatibility proxy, install/operations/troubleshooting/upgrade docs, dependency/license review, version metadata/labels/release scripts, container verification, internal security review and independent-review package. |
| CalVer | ADOPTED | `2026.12.0` (`initial-release`, `not-published`); `VERSION`, package, lockfile, metadata, `version.json`, footer and OCI labels checked. No tag/push/publish/deploy. |
| Independent review | NOT PERFORMED | Internal review is **not** independent approval. Owner must commission it before public/production use. |

## Verification recorded in this packet

| Check | Result |
|---|---|
| `npm run gate` | HISTORICAL PASS (1.0.1 era), 27 s: 18 test files / 123 tests, contract/version/secret/license/dependency checks and production build. Re-run against 1.7.0 before release. |
| `bash tests/integration/run.sh` | PASS: 6 Playwright tests, 54 recorded checks, 32.4 s, fresh real API 1.0.0/PostgreSQL/Mailpit/HTTPS nginx/Chromium |
| `node ../melodee/scripts/dev_auth_boundary.mjs` | PASS: 100/100 real-browser checks against the running local installation (all protected routes, magic link, passkey, non-admin denial, revoked session, logout/Back, API outage, continuations, light/dark) |
| Contract served bytes/header/ETag | PASS (live) |
| Container static/HTTPS/header/label check | PASS (`scripts/verify-container.sh`) |
| Accessibility (axe, serious/critical) | PASS on login, device review, contacts, passkeys, sessions, automation, compatibility, recovery, bootstrap and security pages |
| Security negatives | PASS: missing CSRF, foreign Origin, foreign-origin refresh, replay, stale session, last-path, cross-account passkey, cancellation, log/browser-storage redaction |

The live harness publishes sanitized evidence in `design/evidence/*-LIVE-REPORT.json`.
See [`MASTER-COMPLETION-AUDIT.md`](evidence/MASTER-COMPLETION-AUDIT.md) and
[`SECURITY-REVIEW.md`](evidence/SECURITY-REVIEW.md).

## External and handoff items

1. **Owner/security:** commission the independent security review and explicitly
   approve release/publication. Self-review is not approval.
2. **Owner/operations:** live Google qualification, physical/synchronized
   authenticators, protected-object restore/recovery, real Android/Admin/MeloAmp
   clients, provider/SMTP outage rehearsal and production deployment approval.
3. **CLI owner:** the CLI now vendors contract 1.7.0; run the joint
   device-grant suite against it.
4. **Admin UI/Android/MeloAmp owners:** the Admin UI and CLI are on `1.7.0`; run
   their own public-client/refresh/handoff qualification. The Auth UI documents
   boundaries; it does not act as a token broker.
5. **API owner (documentation):** publish concrete response schemas for contacts,
   identities and account sessions; consider a return URL or distinct redirect
   URI for browser Google linking; publish the public Google client ID in
   capability discovery; return the JSON error envelope for unknown authenticated
   API routes; document session-revocation recent-auth policy.
6. **Owner/design:** the supplied official circular badge asset is now used for
   the standalone account-access shell; confirm redistribution terms for the
   vendored proprietary OpenAPI artifact.
7. **API/owner:** do not deploy this tree without HTTPS, independent review and
   owner authorization.

## Next action

Commit nothing without owner instruction. The next executable step is to run the
final gate on the exact reviewed tree, then hand the
[independent review package](evidence/INDEPENDENT-REVIEW-PACKAGE.md) to an
independent reviewer and commission live-provider/hardware/real-client
qualification. Do not publish, tag or deploy.
