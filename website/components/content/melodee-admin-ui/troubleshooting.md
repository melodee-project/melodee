---
title: "Troubleshooting"
sidebar_label: "Troubleshooting"
slug: "/melodee-admin-ui/troubleshooting/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.14</code>. License MIT. Status: release candidate 2026.12.14; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

## The browser is sent to sign in

The API-owned cookie session is absent or expired. The admin application replaces
its document with the same-origin Melodee Auth UI immediately; it never renders a
login form. Sign in there, then return to the safe continuation. If the Auth UI
cannot be reached, the admin UI shows the service-unavailable state with Retry.

## A page says “Access restricted” (403)

The authenticated account lacks the capability enforced by the server. This is not
a login loop. Ask an administrator with `admin_accounts` to grant the required
capability. Authorization is established by one authenticated
`GET /api/v1/auth/principal` read and mapped in memory; unknown capabilities are
ignored. Use System Status to confirm the API is reachable.

## “The API response did not match the pinned contract”

A response failed schema validation, or the served contract has drifted. Open
System Status and compare the served SHA-256/version with the pinned values. Record
the request id and the mismatched endpoint. Do not coerce the payload or disable
validation; route the contract fix upstream.

## Progress stream disconnected

The selected job's SSE stream closed. The UI reconnects with bounded backoff and
falls back to a 10-second GET poll. Progress is not invented while disconnected.
Refresh or re-select the job.

## A destructive action is disabled

It is intentionally gated. Check the notice for the exact operation/constraint and
see `design/evidence/implementation/contract-gaps.md`. Do not work around a gate
by calling the API from the browser console.

## Clipboard copy fails

The browser denied clipboard access. Select the value manually. Secrets remain in
memory only; closing the view discards them and they cannot be restored.

## The Auth UI cannot be reached

The admin UI cannot verify a session and shows an unavailable state with Retry. It
does not fall back to a local sign-in, credentials or a cross-origin API. Check the
reverse proxy route for `/auth/` and the API health.

## Screenshots or visual checks fail

Start the fixture API and Vite dev server first:

```bash
node tests/fixtures/mock-api.mjs
npm run dev
node tests/visual/sweep.mjs
```

The mock is test-only. If a route is expected to show real data, run the
disposable real-stack integration instead of assuming the fixture is the product.
