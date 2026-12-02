> **Historical evidence (development-era contract 1.6.2).** The API 1.0.0
> re-verification is in [`A3-DEVICE-LIVE-REPORT.json`](A3-DEVICE-LIVE-REPORT.json)
> and [`MASTER-COMPLETION-AUDIT.md`](MASTER-COMPLETION-AUDIT.md). The CLI pin used
> here predates 1.0.0; the current device proof uses a deterministic native client.

# A0–A3 implementation and verification report

**Date:** 2026-11-30 UTC (2026-11-29/30 America/Chicago)
**Result:** A0–A3 source candidate verified on a disposable real stack. This is
**not** production qualification. The ordinary gate and the real-browser harness
passed on the source tree described below. A4–A10 and independent security review
remain.

## 1. Revisions and environment

| Item | Value |
|---|---|
| Auth UI starting HEAD | `2db78ee` (design docs), committed app source `b5ba2d2` |
| Auth UI working tree | Uncommitted A0–A3 changes; HEAD was `d0742f8` when this report was written |
| Owner edit preserved | `STARTER-OVERLAY.md` deletion was already present and left untouched |
| API | `melodee-api` commit `de68d90e0f26faa20514f8099ceeb3218e285c06`, OpenAPI `3.1.0`, contract `1.6.2` |
| CLI | `melodee-cli` commit `b3cfcc05953e8f17f0c63047078d20c903703f38`, version `0.1.0` |
| Contract artifact | SHA-256 `78db671ecada66155acf852872eedf872b0985bb7681ebab0d0c4edfb9d5bea1`, 211,898 bytes |
| Node / npm | `22.23.1` / `10.9.8`, lockfile v3 |
| Rust / Cargo | `1.100.1` / `1.100.1` |
| PostgreSQL | client `18.3`; disposable server image `postgres:18-alpine` (`sha256:10a5c69a8303…`) |
| SMTP capture | `axllent/mailpit:latest` (`sha256:9b3a463be153…`), disposable |
| UI server | nginx `1.29.8` from `nginx:1.29-alpine`; OCI image built from this tree |
| Browser | Chromium for Testing `159.0.8154.6`, Playwright `1.65.1` |
| CLI store | `systemd-creds --user` (`systemd 262`) on Linux |

The API HEAD advanced from `185adb6` to `de68d90` (1.6.2) during this packet
and the CLI HEAD advanced from `82d2dce` to `b3cfcc05`; the harness exports and
builds only the committed pins. The pin was refreshed to the committed 1.6.2
artifact and the full harness re-ran. After the run, the API HEAD advanced again
to `480eb9e` (a quality-store fix); that commit publishes the identical 1.6.2
artifact/hash and does not change auth code, so `de68d90` remains the pinned,
reproducible build revision. Later sibling commits were not used. The Auth UI repository was the only repository modified by this
agent.

## 2. A0 baseline (recorded before implementation)

Starting `git status`: only the owner's `D STARTER-OVERLAY.md` was present.
The existing proof of concept was run before refactoring:

| Command | Result |
|---|---|
| `npm test` | 3/3 passed; Vitest 5.1.2; 2.09 s |
| `npm run build` | passed; Vite 7.3.8; 1.91 s; 750 modules |

The three original behaviors (neutral link request, review/approve with consent,
deny without a credential) were retained as equivalent TypeScript tests and
expanded into the 54-test fast suite. The proof-of-concept source was refactored
file by file, not deleted and recreated.

## 3. Fast ordinary gate

Command:

```sh
npm run gate
```

The gate runs Prettier check, ESLint, strict `tsc`, OpenAPI contract drift,
repository secret/privacy scan, offline dependency review, Vitest and a production
build. It requires no network, API, database, SMTP, browser or production data.

**Result:** PASS, **19.5 s** wall clock on the owner host (gate only; dependency
installation excluded). 54 tests in 7 files. Contract gate reported `1.6.2`,
artifact `78db671ecada…`, 114 operations, 6 required operations. Secret scan
covered 84 repository text files including untracked working-tree files.
Dependency review found 27 direct dependencies and lockfile v3.

A fresh `npm ci` was run from the committed `package-lock.json` before the final
gate; see the command log summary below.

## 4. Contract pinning and served contract

`contracts/openapi/v1/openapi.json` is copied byte-for-byte from API commit
`de68d90e…`. `src/api/schema.d.ts` is generated deterministically with
`openapi-typescript 7.13.0`; `npm run contract:check` regenerates and compares it,
checks the SHA-256/size/version, and requires the six consumed operations.

The live harness fetched `GET /api/v1/openapi.json` through the HTTPS front door
and compared the bytes to the vendored file: identical. It parsed the served
document as OpenAPI `3.1.0`, contract `1.6.2`.

Recorded contract gaps: magic-link schemas incomplete; confirm returns a raw
bearer in JSON (UI discards it); three-vs-eight scope documentation mismatch;
no supported account/contact bootstrap; incomplete error status documentation.
Details and upstream handoff are in
[`contracts/openapi/README.md`](../../contracts/openapi/README.md).

## 5. P0 baseline-review closure

| Finding | Change | Regression / live evidence |
|---|---|---|
| BR-01 auto-confirm on render | Explicit confirmation button; token captured once into memory, stripped from URL; response body discarded | `ConfirmPage.test.tsx`: render/prefetch does not call fetch; live prefetch left `consumed_at NULL`, explicit action consumed once; replay rejected |
| BR-02 mutable code sent to decision | Immutable reviewed snapshot; decision sends snapshot code; editing input resets review | `state.test.ts`, `DevicePage.test.tsx`; live reviewed code and approval body checked |
| BR-03 consent survived new lookup; no race guard | Every code edit/lookup/expiry invalidates snapshot + consent; generation counter + AbortController ignores stale responses | `state.test.ts` out-of-order test; `DevicePage.test.tsx` stale response test |
| BR-04 logout always navigated | Navigate only on confirmed 204; 401 says “already signed out”; network/5xx shows failure and stays | `DevicePage.test.tsx` network-failure and 401 tests; live logout revocation |
| BR-05 401/403 conflated; context lost | 401 → session sign-in; 403 `reauthentication_required` → recent-auth step-up; safe local continuation only | live step-up/re-sign-in; `continuation.test.ts` hostile paths |
| BR-06 opaque scopes/account/instance | Exact scope IDs + explanations, elevated badges, instance origin, account ID, expiry, unknown-scope block | `scopes.test.ts`; `DevicePage.test.tsx`; live review assertions |
| BR-07 cross-origin API base/host-specific headers | Relative same-origin client only; actual nginx headers, CSP, no-store; no runtime API base | live HTTPS header check; CSP/route/deep-link test |
| BR-08 loose API parsing | Allowlisted typed functions, runtime validators, structured errors, no retries | `client`/endpoint tests; live negative statuses |
| BR-09 only three mock tests | 52 fast tests + real browser/CLI harness | `npm test`; live report |
| BR-10 plain JS/no gate | Strict TS, Router v7, modular features, lint/format/contract/secret/deps/build gate, CI workflow | `npm run gate`; CI file |
| BR-11 cookie behavior assumed | Cookie-only browser session verified live; CSRF/origin negative tests | live cookie attributes and 403 checks |
| BR-12 future account surface | Not implemented or claimed | A4–A10 remain |

## 6. Real A3 vertical proof

Command:

```sh
bash tests/integration/run.sh
```

The harness:

1. exported pinned API/CLI commits with `git archive` and built them with
   `cargo build --release --locked`;
2. applied pinned migrations through the API's own migration runner and created
   one marked test-only account + verified contact with the API's controlled-test
   helper (no session/cookie/credential/approval);
3. started Mailpit and the real API;
4. built the OCI image from the committed npm lockfile and served it over HTTPS
   through nginx with a disposable test CA trusted by Chromium’s normal
   certificate validation;
5. ran Chromium and the compiled CLI through the full lifecycle.

**Result:** PASS. Playwright A3 test 25.0 s in the combined A0–A4 run; A4 adds
3.0 s and the combined suite completes in 29.4 s after builds. Sanitized machine-readable evidence:
[`A3-LIVE-REPORT-1.6.2.json`](A3-LIVE-REPORT-1.6.2.json). Recorded checks include:

- CLI printed the API-supplied absolute `https://…/auth/device` URI.
- Captured SMTP link was requested with neutral feedback.
- A mail-scanner-style GET left the link unconsumed (DB `consumed_at IS NULL`).
- Explicit confirmation consumed it; a replay was rejected.
- Session cookie was HttpOnly, Secure, SameSite=Lax; CSRF cookie readable.
- Missing CSRF token and foreign Origin were both rejected without losing the
  session.
- Review showed account, client, exact scope, expiry and instance; approval was
  disabled before consent.
- Consent issued a real scoped credential; CLI polled, stored it via
  `systemd-creds`, verified it and read authorized catalog data.
- A read-only credential was refused favorite write and reporting/admin scopes.
- CLI logout revoked the remote credential and removed only its local copy.
- A stale session triggered recent-auth step-up; approval did not happen
  automatically; explicit re-sign-in then permitted approval.
- Browser denial produced `AUTH_DENIED` and no stored credential.
- Further decisions hit the live 429 attempt budget.
- Expired device code produced `AUTH_EXPIRED` and no credential.
- Browser logout cleared cookies and revoked the interactive session.
- Served OpenAPI bytes exactly matched the pinned 1.6.2 artifact.
- Actual HTTPS headers, no-store, JSON API 404s and SPA deep links were checked.
- No token/code in local/session storage or IndexedDB; no external browser
  requests.
- nginx and API logs contained no token, code, email or bearer value.

The harness used a **loopback HTTP API target for the compiled CLI** because the
CLI’s Rust TLS trust store does not use the user NSS test CA. The browser used the
HTTPS front door exclusively. Production CLI operation remains HTTPS and was not
qualified by this packet.

## 7. Acceptance matrix (A0–A3)

| ID | Status | Evidence |
|---|---|---|
| AC-01 | PASS | Starting HEAD/status recorded; source preserved and refactored; no sibling writes |
| AC-02 | PASS | `npm run gate`; fresh `npm ci`; strict TS/Router/lint/format/build |
| AC-03 | PASS | Vendored digest + generated types + live served-byte equality |
| AC-04 | PASS | Live neutral request feedback; unit status/error tests |
| AC-05 | PASS | Live prefetch did not consume; explicit confirmation required |
| AC-06 | PASS | Live explicit once/replay; unit double-click confirmation |
| AC-07 | PASS | URL token stripped; no persistent storage; no external requests; logs clean |
| AC-08 | PASS* | Live HttpOnly/Secure/SameSite + CSRF/origin negative. *CG-01: API still returns a bearer in the confirm body; UI discards it |
| AC-09 | PASS | Allowlisted continuation live; hostile/encoded paths unit-rejected; re-entry explained |
| AC-10 | PASS | Live 204 revocation; unit network failure/401 keep truthful state |
| AC-11 | PASS | Live account/client/scope/expiry/instance review |
| AC-12 | PASS | Live approval disabled without consent; deny without consent live/unit |
| AC-13 | PASS | Unit + browser code edit resets review/consent; immutable approval body |
| AC-14 | PASS | Unit out-of-order lookup ignored; live stale session invalidated step-up |
| AC-15 | PASS | Live unknown/consumed/expired/rate-limited responses; no credential |
| AC-16 | PASS | Unit all eight scopes/elevated/unknown; live known scope + UI |
| AC-17 | PASS | Live step-up and explicit re-sign-in; no auto-approval |
| AC-18 | PASS | Unit double submission and ambiguous transport; no false success |
| AC-19 | PASS | Live axe (no serious/critical), keyboard sign-in, mobile width/overflow, contrast; manual desktop/mobile visual review of login and review pages |
| AC-20 | PASS | Live deep links, API path precedence, JSON 404, OCI nginx |
| AC-21 | PASS | Live CSP/frame/no-store/headers on HTTPS; no dev policy |
| AC-22 | PASS* | Pinned API/CLI/DB/SMTP start and cleanup; *account/contact created with the API crate’s controlled-test helper because no published operator bootstrap exists (CG-04) |
| AC-23 | PASS | Real CLI printed API-supplied absolute URI; browser entered code |
| AC-24 | PASS | Genuine captured email link + explicit confirmation; no injected cookie/token |
| AC-25 | PASS | CLI polling, encrypted store, verification and authorized read |
| AC-26 | PASS | Read-only credential refused favorite/admin requests |
| AC-27 | PASS | Live denial and expiry; no stored credential |
| AC-28 | PASS | Live CLI remote revocation and browser session revocation |
| AC-29 | PASS | No token/code/email in logs, storage, report or browser traces; traces/screenshots disabled |
| AC-30 | PASS* | OCI image built and run from committed lockfile; docs and platform limits recorded; clean-host/CI reproduction not independently qualified |

A4–A10 are **not applicable to this packet** and are not claimed. No production,
provider, passkey, Google, account-management, recovery or client-integration
qualification is implied.

## 8. Command summary

| Command | Result |
|---|---|
| `npm ci` | PASS from committed lockfile (4.5 s) |
| `npm run gate` | PASS, 19.5 s (format, lint, typecheck, contract, secrets, deps, 54 tests, build) |
| `npm run contract:check` | PASS (1.6.2, 114 ops, generated types current) |
| `npm run secrets:check` | PASS (84 repository text files) |
| `npm run deps:check` | PASS (27 direct deps, lockfile v3) |
| `npm test` | PASS (7 files / 54 tests) |
| `npm run build` | PASS (Vite 7.3.8) |
| `bash tests/integration/run.sh` | PASS (real API/DB/SMTP/CLI/Chromium/nginx) |

## 9. Remaining gaps and handoff

1. **CG-01 (API):** remove the raw session bearer from magic-link confirm JSON
   for browser use, or publish and document a cookie-only contract.
2. **CG-02/CG-05 (API):** publish exact magic-link request/confirm and error
   schemas/statuses.
3. **CG-04 (API):** provide a supported account/verified-contact bootstrap; the
   disposable harness fixture is not production setup.
4. **CG-03 (API docs):** reconcile the three-scope CLI doc with the eight
   compiled/published scopes.
5. **Owner/design:** official logo asset or explicit neutral-text decision.
6. **Security:** independent review (AC-50), threat model and deployment
   qualification remain.
7. **Qualification limits:** Chromium only; Linux `systemd-creds` only; test CA
   on loopback; no public hostname/TLS/load-balancer/backup rehearsal; integration
   is not a portable CI gate.
8. **A4–A10:** passkeys, Google, account, automation, recovery, client
   integration, independent review and release approval remain future packets.

## 10. Next packet

Start **A4 (passkeys)** from the published ceremony/cookie contract, with an
explicit RP configuration and virtual-authenticator negative tests. In parallel,
the API owner should close CG-01/CG-02/CG-04 before any production claim. Do not
deploy this tree without owner authorization and independent security review.
