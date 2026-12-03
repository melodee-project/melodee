# Real-browser boundary journeys — 2026-12-02

Stack: isolated candidate `audit-final-1` (same as accessibility evidence).

```bash
DEV_ORIGIN=https://audit-final-1.localhost:18443 \
DEV_MAILPIT=http://127.0.0.1:18025 \
DEV_LOGIN_EMAIL=dev-verify@melodee.localhost \
DEV_CERT_SPKI=<pinned-dev-cert-spki> \
DEV_EVIDENCE_DIR=dev/qualification/audit-final-1/evidence/browser-boundaries5 \
node scripts/dev_browser_boundaries.mjs
```

Result: `20/20 checks passed`.

Covered:
- Anonymous `/auth/account` shows sign-in only (no account tabs, Sign out or
  private reads); anonymous `/auth/device` explains sign-in and exposes no
  approval control.
- Signed-in account readiness reports "Sign-in and recovery are ready" after the
  first-run durable contact is enrolled.
- Cold links render Artist, Track, Release, storage asset, merge-history list,
  artwork maintenance and inbound browsing without a broken state; the inbound
  browser shows the synthetic fixture directory.
- An explicitly shared private playlist opens anonymously through
  `/auth/share/<token>` with shared Tracks and a real ranged (HTTP 206) playback
  request; the recipient page makes only public-share API calls.
- Logout in a second tab of the same browser context clears the protected shell
  in the first tab, and Back cannot restore the signed-out shell.

Not covered: long-lived bfcache process suspension (Back/forward is exercised),
cross-browser engines, and physical devices.

## Clean assembled candidate (audit-final-3)

Rerun against the clean candidate built from `32d28ae` (immutable snapshots,
`releaseCandidate=true`, not published): **27/27 checks passed**, including the
frozen/suspended-tab logout invalidation, constrained-network login and
storage-failure diagnostics.
