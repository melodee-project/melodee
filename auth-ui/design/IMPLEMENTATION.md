# Implementation plan and status

**Status:** A0–A10 implemented in this tree; the `1.0.1` remediation contract is
adopted, with live verification recorded against `1.0.0` and `1.0.1` live
re-qualification pending.
Automated fast and disposable live verification are recorded in
[`evidence/MASTER-COMPLETION-AUDIT.md`](evidence/MASTER-COMPLETION-AUDIT.md).
External qualification (live Google, hardware/synced passkeys, protected-object
recovery, real CLI/Admin/Android/MeloAmp clients, independent security review and
owner release authorization) remains outstanding. Do not advance through
security or provider dependencies by manufacturing endpoints or success.

| Packet | Work | Exit gate | Status |
|---|---|---|---|
| A0 Foundation | Preserve source; pin contract; strict TS; Router v7; modular features; generated types; format/lint/typecheck/contract/version/secrets/licenses/deps/tests/build/CI | AC-01–03 | COMPLETE |
| A1 Browser sign-in | Capability-driven methods; neutral request; explicit confirm; safe continuation including same-origin Admin UI destinations; cookie-only session; refresh; CSRF/origin; sign-out | AC-04–10, AC-19 | COMPLETE |
| A2 Device flow | Immutable reviewed snapshot; invalidation; stale guards; scope catalog; expiry; step-up; denial; double-submit | AC-11–18 | COMPLETE |
| A3 Real vertical proof | Pinned API/DB/SMTP/HTTPS proxy/Chromium; native device client; least privilege; revocation; logs/headers | AC-20–30 | COMPLETE (CLI joint test external) |
| A4 Passkeys | Discoverable sign-in; enrollment; labels/metadata; revocation; genuine step-up; cancellation; capability/storage; last path | AC-31–34 | COMPLETE (AC-34 external) |
| A5 Google | Capability-gated sign-in; nonce/ID-token linking; unlink; conflict; existing-account policy; cancellation | AC-35–37 | COMPLETE (live provider external) |
| A6 Account | Contacts/verification; identities; sessions; current session; revoke one/all others; recent-auth | AC-38–40 | COMPLETE |
| A7 Automation | Scoped list/issue/one-time reveal/revoke; expiry; least privilege; compatibility credentials | AC-41–43 | COMPLETE |
| A8 Recovery | Neutral request; explicit confirm; single-use; all-session invalidation; bootstrap; replay | AC-44–46 | COMPLETE (AC-46 rehearsal external) |
| A9 Client integration | Same-origin browser identity; device/native boundaries; public-client documentation | AC-47–49 | PARTIAL: Auth UI side complete; sibling clients external |
| A10 Release | OCI/static packaging; headers; proxy; docs; dependency/license review; CalVer; container check; security review package | AC-50–53 | IMPLEMENTED; independent review/owner approval external |

## Suggested status vocabulary

`NOT STARTED`, `IN PROGRESS`, `IMPLEMENTED / FAST VERIFIED`, `LIVE VERIFIED`,
`BLOCKED`, `QUALIFIED` (only for the named gate). A passed mock never qualifies a
real provider/client. An external blocker records the dependency, reproduction,
owner/action and what can be done independently.

## Engineering rules preserved

* Preserve working source and tests; improve incrementally.
* API owns identity, credentials, sessions, cookies, grants, capabilities,
  recovery and audit; no SQL, custom crypto, token verification or authorization
  duplication in the UI.
* Contract authority is the tagged artifact plus verified source behavior.
  Record gaps upstream; never invent routes or fields.
* Never persist reusable credentials in JavaScript-accessible storage. One-time
  secrets live only in memory for the intended interaction.
* Explicit confirmation for sign-in, recovery, contact verification, consent,
  linking, revocation and secret reveal. No automatic consumption on render.
* Same-origin relative API requests with credentials; no CORS fallback; no
  client-side authorization.
* Real integration evidence is separate from fast deterministic tests; never
  replace it with mocks alone.
