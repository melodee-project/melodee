# Baseline review — committed proof of concept

**Follow-up:** the A0–A3 implementation report records closure/tests for
BR-01–BR-11 plus the live browser-to-CLI proof. This page remains the historical
baseline review.

**Method:** read-only GitHub inspection on 2026-11-29 America/Chicago. No local clone or test execution. This is a source review and prioritization, not a penetration test or production security audit.

Auth UI commit [`b5ba2d28fddf8299ff13180896c65a0995eea5b3`](https://github.com/melodee-project/melodee-auth-ui/commit/b5ba2d28fddf8299ff13180896c65a0995eea5b3) introduced existing Vite/React/Mantine app, package lock, `src/App.jsx`, `src/api.js`, `src/App.test.jsx`, `index.html`, `public/_headers`, README, and supporting files. Its genesis is the API's [authorized completion audit](https://github.com/melodee-project/melodee-api/blob/185adb6795337a5f0c1ac46398d6fa66a1504325/design/evidence/implementation/authorized-completion-audit.md), which explicitly mentions sibling Auth UI work and 3 UI tests + passing build. CLI [C4 evidence](https://github.com/melodee-project/melodee-cli/blob/main/design/evidence/C4-AUTH.md) reports real API qualification but approval via disposable authorized session, not browser. API latest observed HEAD `185adb6795337a5f0c1ac46398d6fa66a1504325` publishes 1.6.0. CLI documents 1.5.4. Recheck both prior to changes.

## Source findings and work items

| ID | Priority | Observed source behavior | Required action / proof |
|---|---|---|---|
| BR-01 | P0 | `ConfirmLink` calls confirm POST automatically in `useEffect` upon opening URL. | Explicit button; no consumption on load/prefetch; strip sensitive query; replay/expiry tests (AC-05–07). |
| BR-02 | P0 | `DeviceApproval` shows details from lookup but `decide` sends current mutable `userCode`; input remains editable. | Immutable reviewed snapshot; invalidation when input changes; regression test (AC-13). |
| BR-03 | P0 | Lookup clears details but not consent; another successful lookup may inherit prior checkbox state. No request-generation guard visible. | Reset consent on all review changes, abort/ignore old results, prevent racing decisions (AC-14/18). |
| BR-04 | P0 | `signOut` navigates to login in `finally`, even on failed API request. | Show failure/unknown outcome; verify session revocation and retry guidance (AC-10). |
| BR-05 | P0 | 401 and 403 treated as login required; `Login` and confirm always lead to `/auth/device`, losing typed request context. | Differentiate session/permission/step-up according to API; preserve safe continuation or explicit reentry (AC-09/17). |
| BR-06 | P0 | Consent shows opaque account ID and scope badges, but no instance label or human scope meanings; approve decision not revalidated locally on expiry. | Exact scope + meaning, instance, expiry, clear elevated access; server remains authoritative (AC-11/15/16). |
| BR-07 | P0 | `VITE_API_BASE_URL` can set cross-origin credentialed target; `_headers` is host-specific and CSP meta cannot enforce all directives. | Same-origin production contract, actual HTTP header enforcement, cache/log/redaction review; HTTPS browser tests (AC-08/20/21/29). |
| BR-08 | P0 | `api.js` accepts arbitrary path/options, parses errors loosely and ignores non-JSON successful content. | Typed allowlisted transport + validation, structured error handling, no silent retries or token retention (AC-03/18). |
| BR-09 | P0 | Only 3 mock tests: request, consent/approve, deny. No confirm, logout, race or real browser proof in committed suite. | Preserve and expand tests, actual browser/CLI integration (AC-22–29). |
| BR-10 | P0 | Plain JSX, path dispatch via `window.location.pathname`, no formal design, contract pin, lint/typecheck or integration gate in package scripts. | Incremental A0; reproducible locked build and checks, docs (AC-01–03). |
| BR-11 | P0 | Upstream contract includes some generic auth objects and `Session` bearer-shaped schema; browser cookie behavior must be established, not assumed from types. | Validate actual responses and cookie-only browser semantics; request upstream clarification if needed (AC-03/08). |
| BR-12 | P0 later | No passkey, Google, account/recovery/automation UI or production deployment qualification observed. | A4–A10 with contract/provider prerequisites, not part of A3 claim. |

Known source behavior is distinct from demonstrated exploitability. The findings require tests and actual server-policy checks. No existing code was altered in this package; no new test has run. Repo clone from this runtime was unavailable (DNS/network); starter is deliberately additive to avoid copying/replacing source or fabricating a lockfile. All sources above are publicly readable repository artifacts retrieved via GitHub integration.
