# Session, authority and continuation remediation (SEC-07/08/18/19)

Status: implemented and locally verified in the `work/audit-remediation-102`
working tree. This is not a commit, publication, deployment, production
qualification or independent security review.

Verified contract: vendored OpenAPI `1.0.1`, artifact
`ac886a264ca030062ed611ebb6aa88ae04eeb70ac8fcb2f64b6ca1df9abf9a8b`
(505,260 bytes, 174 paths / 199 operations / 245 schemas), which includes
`GET /api/v1/auth/principal`.

## SEC-18 — one principal read replaces administrative probes

- `AdminAccessProvider` makes exactly one authenticated call to
  `GET /api/v1/auth/principal` after the session check. It no longer reads
  `/api/v1/admin/job-controls`, `/api/v1/admin/reviews`,
  `/api/v1/admin/storage/volumes`, `/api/v1/admin/reports/snapshots` or
  `/api/v1/admin/accounts` to infer authority. `probeStatus` was removed from
  `src/api/transport.ts`.
- Effective capabilities map every known capability to `granted` or `denied`
  from the principal response; unknown names are ignored and never treated as a
  grant. Fail-closed outcomes: 401 → anonymous, 403 → standalone denial,
  disabled account or an automation-scope credential → no interactive
  administration authority, network/other status → standalone unavailable.
- `src/app/navigation.ts` now filters both the side navigation and the top tabs
  from the effective capabilities, and `pathRequirement` /
  `satisfiesRequirement` gate direct routes before any page mounts. A forbidden
  direct URL renders the standalone "Access restricted" view with the missing
  capability named, no shell and no protected read.
- `CapabilitiesProvider` continues to publish the same map to page-level
  controls; the server still authorizes every request independently.
- Revalidation on window focus/visibility and the explicit "Check access again"
  action refresh the principal, so a removed grant updates presentation.

Evidence:

- `src/app/AdminAccessBoundary.test.tsx` — one principal call and zero
  `/api/v1/admin/` reads; reports-only, jobs-only and provider-only navigation;
  direct forbidden route denial with no protected read; ordinary account;
  unavailable, forbidden, expired, disabled and automation-scope fail-closed
  cases; capability removal updates navigation.
- `tests/e2e/admin.spec.ts` — "authority is established by one principal
  response, not administrative probes", "reports-only account sees only reports
  navigation and a direct storage URL is a standalone denial", "jobs-only and
  provider-only accounts see their own navigation only".

## SEC-07 — one cross-application refresh protocol

- `src/shared/session-protocol.ts` is duplicated byte-for-byte in `admin-ui` and
  `auth-ui`. Both applications use the same Web Lock name
  (`melodee.session.refresh`), the same same-origin coordination keys and the
  same bounded fallback.
- When Web Locks are unavailable the protocol uses a bounded, jittered
  same-origin storage lease. If the lease cannot be acquired inside the bounded
  wait it raises `SessionCoordinationError` instead of refreshing blindly.
- A caller that asked for a refresh before another tab completed one skips its
  own rotation (`performed: false`) and retries the original request against the
  shared, already-rotated cookie. The server's replay defence is unchanged: a
  genuinely replayed rotated credential is still rejected and its family
  revoked.
- `src/api/transport.ts` (Admin) and `src/api/client.ts` (Auth) no longer call
  the refresh endpoint directly.

Evidence:

- `src/shared/session-protocol.test.ts` (identical in both applications): two
  protocol instances sharing one storage area and channel bus; Web Locks and
  Web Locks-disabled runs; slow first response; lost response releases
  coordination and allows a retry; bounded failure when coordination cannot be
  acquired; invalidation payload contains no cookie/token; storage-event
  fallback when BroadcastChannel is unavailable.
- Cross-application identity is enforced by `scripts/check-cross-app.mjs`
  (wired into `admin-ui/scripts/do-prechecks.py` and the Auth UI gate).

## SEC-08 — cross-tab, failure-aware logout and invalidation

- `SessionProvider` in both applications subscribes to the shared same-origin
  invalidation signal. Logout in either application clears protected state in
  every active same-origin tab; only a non-secret `{kind, reason, at}` payload
  is broadcast, and a non-secret timestamp is persisted.
- A `pageshow` with `persisted: true` (bfcache restore) and a
  `visibilitychange` to visible first compare the invalidation epoch. A changed
  epoch clears state synchronously before protected content is trusted; an
  unchanged epoch revalidates against the API instead of trusting the restored
  DOM. Browser Back therefore cannot restore the signed-out shell.
- `signOut()` always clears local private state and publishes the invalidation,
  but reports the server outcome truthfully: `revoked`, `already_signed_out`
  (the refresh credential was rejected, so no session can remain) or
  `unconfirmed` (network failure, server error or lost response).
- The Admin boundary renders a standalone "Sign-out could not be confirmed"
  view with "Retry server sign-out"; the Auth account/device surfaces keep the
  private layout cleared and expose the same retry. A later retry completes
  server-side logout when the API is reachable.
- The Admin transport distinguishes a rejected refresh (401 → the session is
  invalid) from a network/coordination failure (reported as unconfirmed), so an
  outage is never presented as a confirmed revocation.

Evidence:

- `src/features/session/SessionProvider.test.tsx` — cross-tab invalidation,
  bfcache restore invalidation, request-never-reached logout (unconfirmed, then
  retry succeeds), response-lost-after-server-commit logout (retry reports
  already signed out), server-error logout stays unconfirmed.
- `tests/e2e/admin.spec.ts` — "logout in one tab clears protected content in
  another tab" (≤1.5 s assertion window), "failed logout clears private UI
  without claiming confirmed revocation, then retries" (server independently
  returns 401 afterwards), "response lost after the server committed revocation
  is not reported as a failure", "logout replaces the admin document and back
  does not restore the shell".

## SEC-19 — one continuation contract, checked for drift

- `src/shared/continuation-contract.ts` and
  `src/shared/continuation-vectors.json` are duplicated byte-for-byte in both
  applications. The contract owns the identical syntax rules, the administration
  route families and the functional-query allowlist; each application adds only
  its own mount point and extra routes.
- `scripts/check-cross-app.mjs` compares the SHA-256 of the shared contract, the
  rule vectors, the session protocol and its test (and the check script itself)
  in both applications. It fails on any one-sided change. It is part of the
  Admin pre-commit gate and the Auth UI `gate` script.
- Vectors cover external URLs, scheme-relative authorities, backslashes,
  traversal (literal and percent-encoded), encoded slashes, fragments, control
  characters, whitespace, overlong values, unsupported/non-allowlisted targets
  and tracking/unknown parameter removal.

Evidence:

- `src/shared/continuation-contract.test.ts` and
  `src/shared/return-to.test.ts` consume the shared vectors and the Admin
  allowlist.
- A one-sided edit to only `auth-ui/src/shared/continuation-contract.ts` made
  both `node admin-ui/scripts/check-cross-app.mjs` and
  `node auth-ui/scripts/check-cross-app.mjs` exit 1 with
  "1 shared contract file(s) diverged"; restoring the identical bytes returned
  `PASS — 5 shared contract file(s) are byte-identical`.

## Verification (literal)

`python3 admin-ui/scripts/do-prechecks.py`:

```
PASS               unit              4.3s  105 passed
PASS               build             6.8s  built in 6.12s
PASS               e2e              69.3s  36 passed
RESULT: PASS — all checks executed and passed. Evidence for review; no commit, publish or deploy authorization is implied.
```

`node admin-ui/scripts/check-cross-app.mjs`:

```
cross-app-contract: PASS — 5 shared contract file(s) are byte-identical between admin-ui and auth-ui (22 parse vectors)
```

## Not qualified

- The Auth UI real-stack Playwright scenarios (`auth-ui/tests/integration`) were
  not run here: they need a disposable PostgreSQL database, a built API binary
  and the TLS helper. The Auth UI gate and component tests ran.
- The browser bfcache restore path is exercised by a deterministic DOM event
  test; a real browser suspension is not reproduced in this run.
- No production qualification, no deployment and no independent security review
  is claimed.
