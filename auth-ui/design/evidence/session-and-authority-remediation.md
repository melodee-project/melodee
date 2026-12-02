# Session, logout and account-boundary remediation (SEC-07/08/09/19)

Status: implemented and locally verified in the `work/audit-remediation-102`
working tree. This is not a commit, publication, deployment, production
qualification or independent security review.

Verified contract: vendored OpenAPI `1.0.1`, artifact
`ac886a264ca030062ed611ebb6aa88ae04eeb70ac8fcb2f64b6ca1df9abf9a8b`
(174 paths / 199 operations / 245 schemas), which includes
`GET /api/v1/auth/principal`.

## SEC-09 — account layouts and device actions behind a validated session

- `src/components/AccountLayout.tsx` performs one session check
  (`GET /api/v1/auth/principal`) before rendering any account tab, the Sign out
  control or the account outlet. While the check runs it renders a loading
  state; anonymous visitors see only a sign-in explanation with a validated
  same-origin continuation. No account-resource read starts for an anonymous
  visitor.
- `src/features/session/SessionProvider.tsx` adds `ensureChecked`, a
  single-flight principal check. A disabled principal, a 401, a failed
  cross-tab invalidation or a bfcache restore clears the authenticated state
  before private content can render again.
- The device page keeps the public code entry but calls the same session check,
  hides Sign out for an anonymous visitor, explains that approval requires
  sign-in, and clears a previously reviewed request when an authenticated
  session ends.
- Login returns to the validated intended account page: the continuation is
  derived from the current account pathname through the shared continuation
  contract and consumed by the existing magic-link/passkey flow.

Evidence:

- `src/routes/AccountLayout.test.tsx` — anonymous route has no account tabs,
  no Sign out and no account-resource reads; exact validated return link;
  authenticated layout; cross-tab sign-out clears account content; stale
  content is not restored on re-render; validated sign-in returns to
  `/auth/account/sessions`.
- `src/routes/AccountOverviewPage.test.tsx`, `src/routes/SessionsPage.test.tsx`
  — anonymous account routes show the sign-in boundary without reading account
  resources.
- `src/routes/DevicePage.test.tsx` — anonymous device entry explains sign-in,
  shows no Sign out, and a 401 lookup asks for sign-in.

## SEC-07/08 — shared refresh coordination and truthful logout

- `src/shared/session-protocol.ts` is byte-identical to the Admin UI copy. Both
  applications use the same Web Lock name and the same bounded same-origin
  storage-lease fallback; a tab that finds another tab already rotated the
  shared cookie skips its own rotation. The server replay defence is unchanged.
- `src/api/client.ts` refreshes only through the shared protocol.
- `SessionProvider` subscribes to the shared invalidation signal: a logout in
  either application clears protected state in every active tab, and a
  suspended/bfcache-restored tab invalidates before trusting restored content.
  Only a non-secret `{kind, reason, at}` payload is broadcast.
- `signOut()` always clears local private state but reports `revoked`,
  `already_signed_out` or `unconfirmed` truthfully. A failed or lost-response
  logout keeps the UI cleared, states that server revocation is unconfirmed and
  offers a retry; a retry that reaches the server completes the revocation, and
  the server then rejects the old family with 401.

Evidence:

- `src/shared/session-protocol.test.ts` (byte-identical to the Admin copy) —
  two-context coordination with and without Web Locks, slow responses, lost
  responses, bounded failure, invalidation payload with no credential, storage
  fallback.
- `src/features/session/SessionProvider.test.tsx` — cross-tab invalidation,
  bfcache restore, request-never-reached vs response-lost logout, server-error
  logout stays unconfirmed.
- `src/routes/AccountLayout.test.tsx` — cross-tab sign-out clears account
  content.

## SEC-19 — shared continuation contract

- `src/shared/continuation-contract.ts` and
  `src/shared/continuation-vectors.json` are byte-identical to the Admin UI
  copies. `src/api/continuation.ts` applies the Auth UI's own exact account
  routes and the `/admin` mount on top of the shared rules.
- `scripts/check-cross-app.mjs` (part of the Auth UI `gate`) compares the shared
  contract, vectors, session protocol and check script in both applications and
  fails on divergence.

Evidence:

- `src/shared/continuation-contract.test.ts` and `src/api/continuation.test.ts`
  — external, scheme-relative, traversal, encoded-bypass, unsupported-target and
  tracking-parameter vectors; administration and account continuations.
- A one-sided edit to the Auth UI contract copy made both applications'
  `check-cross-app.mjs` exit 1; restoring identical bytes returned `PASS — 5
shared contract file(s) are byte-identical`.

## Verification (literal)

`npm --prefix auth-ui run gate` exited `0` (2026-12-01, against artifact
`ac886a26…`):

```
contract:check: OK (1.0.1, ac886a264ca0…, 199 operations, 40 required)
cross-app-contract: PASS — 5 shared contract file(s) are byte-identical between admin-ui and auth-ui (22 parse vectors)
 Test Files  24 passed (24)
      Tests  202 passed (202)
✓ built in 3.06s
AUTH_GATE_EXIT=0
```

## Not qualified

- Auth UI real-stack Playwright suites (`tests/integration`) require a disposable
  PostgreSQL database, a built API binary and TLS; they were not run here.
- The bfcache path is covered by a deterministic DOM event test, not a real
  browser suspension.
- No production qualification, deployment or independent security review is
  claimed.
