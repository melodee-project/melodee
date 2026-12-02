# Acceptance register

Status terms: **PASS** = automated evidence exists for the named gate; **PARTIAL**
= some sub-cases verified, external cases outstanding; **NOT RUN** = no evidence;
**BLOCKED** = an external dependency prevents the outcome. The master audit
[`evidence/MASTER-COMPLETION-AUDIT.md`](evidence/MASTER-COMPLETION-AUDIT.md)
contains the detailed mapping and commands.

| ID | Observable outcome | Status | Evidence / boundary |
|---|---|---|---|
| AC-01 | Existing PoC preserved; baseline/current HEAD recorded; no unauthorized sibling changes. | PASS | Git history preserved; API/CLI read-only; master audit |
| AC-02 | Locked install, strict TS, Router, lint/format, unit, build, contract drift reproducibly pass. | PASS | `npm run gate` |
| AC-03 | Actual artifact digest/version and generated contract match; incomplete schemas recorded. | PASS | Digest/surface/gate; API-BASELINE gaps |
| AC-04 | Known/unknown email requests use neutral feedback; errors/rate limits useful without enumeration. | PASS | Unit + live device/sign-in |
| AC-05 | Loading/prefetch/revisiting/JS render do not consume the link. | PASS | Unit + live prefetch/unconsumed check |
| AC-06 | Explicit confirm succeeds once; replay/invalid/expired rejected; double click no second session. | PASS | Unit + live replay |
| AC-07 | Sensitive URL removed; no secret in JS storage/logs/artifacts; no external request/referrer leak. | PASS | Unit + live storage/log checks |
| AC-08 | HttpOnly/Secure/SameSite cookie; no bearer persisted; mutations require CSRF/Origin. | PASS | Live cookie + negative tests |
| AC-09 | Valid local continuation works, including documented `/admin/…` route families with functional query state; tracking/unknown parameters removed; hostile/encoded/external/non-allowlisted rejected; lost context re-entry. | PASS | Unit + live hostile and Admin UI continuation |
| AC-10 | Logout revokes; failure not reported as success; expired/forbidden distinct. | PASS | Unit + live sign-out/401 |
| AC-11 | Device entry/lookup shows exact account/client/scopes/expiry/instance. | PASS | Unit + live review |
| AC-12 | No consent, no approval mutation; denial needs no consent. | PASS | Unit + live denial |
| AC-13 | Code change resets consent and uses reviewed immutable code. | PASS | Unit + live regression |
| AC-14 | Repeated/concurrent/out-of-order lookup or account change invalidates stale consent. | PASS | Unit reducer tests + live fresh review |
| AC-15 | Expired/unknown/consumed/unauthorized/rate-limited responses truthful; no issuance. | PASS | Unit + live rate limit/expiry |
| AC-16 | Every known scope has ID/explanation; elevated distinct; unknown fails safely. | PASS | Unit + live review |
| AC-17 | Step-up/re-auth as contract permits; no auto-approval after sign-in. | PASS | Live device and account step-up |
| AC-18 | Double click/ambiguous failure cannot silently retry or falsely claim result. | PASS | Unit + live double-submit/ambiguous |
| AC-19 | Keyboard/mobile/desktop, labels/focus/status, contrast; no accidental authorization. | PASS | Axe desktop/mobile + unit interactions |
| AC-20 | Static build serves deep links; API errors stay non-HTML; backend paths never SPA. | PASS | Live HTTPS/nginx checks |
| AC-21 | Security headers, no-store, framing, CSP enforced, no dev policy in production. | PASS | Live headers + container check |
| AC-22 | Pinned real API/DB/SMTP/etc. start isolated and clean up; exact artifacts recorded. | PASS | Harness + evidence metadata |
| AC-23 | Native client issues a genuine device request and prints the API absolute URI. | PASS | Deterministic client, live |
| AC-24 | Sign-in through captured email, explicit confirmation; no injected cookie/token. | PASS | Live browser |
| AC-25 | Browser consent grants scoped credential; native client polls and verifies authorized data. | PASS | Live deterministic client; encrypted CLI store not in this suite |
| AC-26 | Least-privilege read credential cannot write/admin; elevated unauthorized refused. | PASS | Live API calls |
| AC-27 | Denial causes client denial/no credential; expiry handled. | PASS | Live denial/expiry |
| AC-28 | Native self-revocation invalidates credential; browser logout revokes session; lifecycles distinct. | PASS | Live self-revoke/browser logout |
| AC-29 | No bearer/code/private email in reports, traces or logs; gate times/revisions recorded. | PASS | Live log/storage scan |
| AC-30 | Independent build/deployment and local getting-started reproducible; platform limits disclosed. | PASS | Gate/build/container/docs |
| AC-31 | Discoverable passkey sign-in uses server challenge and cookie session; cancellation/invalid proof fail. | PASS | Live virtual authenticator |
| AC-32 | Registration/step-up require fresh authorized session, deliberate action, valid ceremony; no replay. | PASS | Live registration/step-up/replay |
| AC-33 | List/revoke own passkeys, labels/metadata, last-path protection, races server-owned. | PASS | Live list/label/remove/last-path/cross-account |
| AC-34 | Actual supported authenticators/browsers and protected-object recovery; no biometric storage. | NOT RUN | Hardware/synced/recovery external |
| AC-35 | Google sign-in uses valid server flow; identity retained; state/nonce/redirect failure rejected. | PARTIAL | Controlled OIDC fixture PASS; live Google NOT RUN |
| AC-36 | Matching email does not auto-link; explicit linking/unlinking policy/last-path checks. | PASS | Live fixture conflict/unlink |
| AC-37 | Provider outage leaves valid sessions and independent methods usable. | NOT RUN | Provider/SMTP outage rehearsal external |
| AC-38 | Account overview/contact verification use real own-account data; no invented fields. | PASS | Live contacts/overview |
| AC-39 | List/revoke sessions, revoke others, ownership; current vs other identified. | PASS | Live multi-session |
| AC-40 | Sensitive changes require recent auth; stale/forbidden without escalation. | PASS | Live passkey step-up and API policy; revocation policy observed |
| AC-41 | Automation list metadata only; least privilege/expiry; issuance needs interactive proof. | PASS | Live create/use/step-up |
| AC-42 | Secret revealed only on issuance, never persisted/logged/re-displayed; copy/loss guidance. | PASS | Live storage/log checks + unit |
| AC-43 | Revocation works; revoked denied; automation cannot create stronger credentials. | PASS | Live API negatives |
| AC-44 | Recovery neutral and confirm deliberate; single-use/expiry; correct owner; sessions invalidated. | PASS | Live SMTP/browser/replay |
| AC-45 | No open signup/default password; controlled bootstrap/invitation and path protection. | PASS | Live operator bootstrap + replay |
| AC-46 | Local recovery works under provider/SMTP outage per reviewed procedures. | NOT RUN | Operator rehearsal external |
| AC-47 | Admin UI shares the browser session, never renders its shell before authorization, automatically redirects anonymous/expired sessions, returns to the intended route, and shows standalone Access Denied for authenticated non-administrators. | PASS | Real-browser local-installation evidence in `design/evidence/auth-boundary/` and Admin UI tests |
| AC-48 | Android/desktop public-client flows use exact redirects/PKCE, no embedded secret. | NOT RUN | Sibling clients external |
| AC-49 | Background playback/refresh and biometric unlock separate; revoke/response-loss validated. | NOT RUN | Real client qualification external |
| AC-50 | Independent security review of actual implementation/threat model; findings closed/accepted. | NOT RUN | Internal review is not independent approval |
| AC-51 | Backup/restore, protected-object/identity recovery, proxy/HTTPS config rehearsed; guide accurate. | PARTIAL | Proxy/HTTPS PASS; backup/restore external |
| AC-52 | Accessibility, provider/platform/browser matrix, performance and failure results complete. | PARTIAL | Chromium/axe PASS; live providers/hardware/other browsers external |
| AC-53 | Owner approves release and deployment; no mock-only production claim. | NOT RUN | Owner authorization explicitly absent |
| AC-54 | Standalone sign-in is branded, presents only API-enabled methods, and gives a pending installation a clear setup entry with the intended continuation. | PASS | Real-browser light/dark captures and unit tests |
