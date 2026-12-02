# Accessibility qualification — 2026-12-02

Scope: real Chromium against the isolated candidate stack (`audit-final-1`, built
from `d3feca6`, dev-topology images, disposable PostgreSQL/library/Mailpit). The
audit signs in through Mailpit, loads authenticated Admin routes, injects
axe-core, walks keyboard focus, opens a real protected job-cancellation dialog,
and measures reflow at 320 CSS px and the 200% zoom equivalent (640 CSS px). It
does not claim WCAG conformance from axe alone.

Command:

```bash
DEV_ORIGIN=https://audit-final-1.localhost:18443 \
DEV_MAILPIT=http://127.0.0.1:18025 \
DEV_LOGIN_EMAIL=dev-verify@melodee.localhost \
DEV_CERT_SPKI=<pinned-dev-cert-spki> \
DEV_EVIDENCE_DIR=dev/qualification/audit-final-1/evidence/a11y-final3 \
node scripts/a11y_audit.mjs
```

Result: `27 passed, 0 failed, 0 serious/critical axe violations`.

Covered: sign-in, catalog browsing, jobs, storage volumes, accounts; axe on admin
dashboard (light/dark) and anonymous login; keyboard tab order and visible focus
(including Mantine input wrappers); protected dialog focus entry, Escape and focus
restoration; no horizontal overflow at 320 CSS px (400% reflow) and 640 CSS px
(200%); no unexpected console/React diagnostics.

Repaired during remediation: global `:focus-visible` indicator rule, mobile brand
width that caused a 9 px overflow at 320 px, and focus restoration after a
URL-driven dialog closes.

Remaining external qualification: a human screen-reader session (Orca is present
on the host but no isolated AT/speech desktop harness is available without using
the owner's session), 400% zoom on a non-headless desktop browser, and
high-contrast OS settings.

## Clean assembled candidate (audit-final-2)

The audit was rerun against the clean candidate built from `ff09561` with
immutable source snapshots (`--require-clean`, all four components
`dirty=false`) and deployed by image ID (api `sha256:216176a5…`, admin-ui
`sha256:b3b25b43…`, auth-ui `sha256:b4191ad6…`, cli `sha256:cfdbbe85…`;
never published). Result: **27/27 checks, zero serious/critical axe results**.
