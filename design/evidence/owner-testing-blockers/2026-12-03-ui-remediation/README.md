# Owner-testing remediation — 2026-12-03

Scope: the five owner-reported administration concerns. This is local engineering
evidence, not an independent acceptance, publication or production qualification.

## 1. Dashboard automatic refresh

- `VITE_DASHBOARD_REFRESH_SECONDS` is the public build option. Default `60`
  seconds; `0` disables automatic refresh. Malformed, fractional, negative and
  over-24-hour values fall back to the default.
- The dashboard still exposes an explicit **Refresh** action and shows the
  configured interval. Auto-refresh pauses while the document is hidden, never
  overlaps an in-flight read and never retries a failed read by itself.
- Changed: `admin-ui/src/shared/runtime-config.ts`,
  `admin-ui/src/shared/useAutoRefresh.ts`, `admin-ui/src/features/overview/OverviewPage.tsx`,
  `admin-ui/Dockerfile`, `compose.dev.yaml`, `admin-ui/docs/deployment.md`,
  `admin-ui/docs/administration.md`.
- Evidence: unit tests for parsing and scheduling; Playwright `overview` route
  passes with the auto-refresh label visible.

## 2. Inbound ingestion log review

The running development stack was inspected at the database, job and API-log
level. Ten synthetic releases were dropped into `incoming/` first, then ten real
test releases were copied from `/mnt/incoming/blackbeard/staging`.

Findings:

1. **Silent permanent failures.** The ten synthetic releases initially produced
   ten `ingest` jobs with `state=failed`, `failure_class=permanent`,
   `reason_code=source.incomplete`. The access log only said
   `worker job finished … state="failed"`; neither the log nor the audit detail
   named the missing field. The failed sources never created an operation, an
   attempt or a review case, so they were absent from the ingestion report and
   the Catalog Corrections queue. This conflicts with the documented rule that an
   incomplete source “must become a review case”.
2. **Fingerprint evidence discarded for ordinary MP3s.** Every asset logged
   `audio fingerprint evidence unavailable; publication is unaffected
   reason="media.unsupported"`. `fpcalc` 1.5.1/FFmpeg emits a complete JSON
   fingerprint and then exits `3` after a benign trailing “Error decoding audio
   frame (End of file)” for MP3s. The old code treated any non-zero exit as
   unsupported, silently losing duplicate-detection evidence for the whole MP3
   library.
3. **Watcher state is intentionally idempotent.** After the first fan-out, each
   scan reported `candidates=11 enqueued=0 skipped=11`. That is correct; a failed
   source is re-enqueued when its files change (the content signature covers
   name, size and mtime), not on every scan.

Fixes:

- `api/src/media/fingerprint.rs`: accept a complete JSON fingerprint and positive
  duration even when `fpcalc` exits non-zero after a trailing decode warning;
  still reject non-zero output with no usable fingerprint as
  `media.unsupported`. Regression test:
  `api/tests/media.rs::audio_fingerprint_survives_a_trailing_mp3_decode_warning`.
- `api/src/job_handlers.rs`: an incomplete source now creates its ingestion
  operation, records an open review case with the missing field names, and writes
  the bounded field list into the audit detail
  (`source.incomplete missing=release_year`). The job still fails permanently
  because the source cannot publish without fabricating metadata.

Verification:

- 9 synthetic releases with a year tag ingested successfully; the one synthetic
  release without a year produced one open review case with field
  `release_year`, and the audit detail named that field.
- 10 real test releases (95 tracks) from `/mnt/incoming/blackbeard/staging` all
  ingested with `new_publication`.
- Catalog after the run: 22 Releases, 131 Tracks, 122 fingerprint rows, one open
  review. The 95 real tracks plus the 27 synthetic tracks all produced
  fingerprint evidence; no `fingerprint evidence unavailable` warning appeared
  after the fix.
- `make test-ingest` on a disposable PostgreSQL cluster: 36 passed, 1 skipped.
- `bash scripts/dev-db.sh run --test auto_ingest`: 2 passed.

Residual limitation: the watcher remembers a failed directory signature and does
not retry it until the files change. This is deliberate, but an operator needs
the review queue to see the missing field; that is now the case. The review
resolution UI does not yet repair the source or replay the ingest automatically.

## 3. Account provisioning for MeloAmp listeners

- The failure was `403 reauthentication_required`, not a missing capability. The
  API requires a recent interactive sign-in (five-minute window) for account
  administration. The Admin UI displayed the denial with no way to step up.
- The Admin UI now detects `reauthentication_required` on account mutations and
  offers **Confirm it's you**, handing off to the dedicated Auth UI with the
  same-origin admin continuation and `reauth=1`. The non-secret draft (display
  name, capability selection, invitation lifetime) is kept in session storage
  and restored on return; nothing is submitted automatically.
- A listener account is the default: no capability selected. The invitation
  lifetime options were corrected to send hours (`24`, `168`, `720`); the old
  labels sent `1`, `7`, `30` hours while displaying days.
- The same step-up action is available on account disable/enable, session
  revocation and capability grant/revoke confirmations.

Changed: `admin-ui/src/app/auth-ui.ts`,
`admin-ui/src/design-system/AsyncBoundary.tsx`,
`admin-ui/src/design-system/ConfirmDialog.tsx`,
`admin-ui/src/features/access/AccountInvitePage.tsx`,
`admin-ui/src/features/access/AccountDetailPage.tsx`.

Evidence: `admin-ui/tests/e2e/admin.spec.ts::account provisioning hands off for
recent auth and restores the draft` passes, including the preserved
`displayName` draft after the simulated Auth UI handoff.

## 4. Track preview

- Added `TrackPreview`: explicit play/pause, seek, elapsed/total time, mute and
  format, with an accessible group name. It streams only the server-reported
  `preferredAsset.streamUrl`, never autoplays, never records a play and never
  changes preferred media.
- Available in the Track detail hero, the Track detail header popover, the
  Tracks list inspector, and the Track detail tabs keep memberships, media
  assets, curation, quality and locks separated.
- Evidence: `admin-ui/tests/e2e/admin.spec.ts::Track detail exposes an editor
  audio preview with explicit controls` asserts the stream URL, enabled control
  and absence of autoplay.

## 5. Admin UI alignment with the design kit

- Header: seven approved tabs with icons (Dashboard, Library, Ingest, Devices,
  API, Reports, Settings), `melodee-admin-ui` brand, matching quick actions.
  Sidebar groups map to a single owning tab; Storage and System sit under
  Settings, Users & Access under Devices, matching the reference renders.
- Overview: line/area ingestion chart, list-row quick actions, auto-refresh
  indicator, no duplicate Import action in the header.
- Catalog: shared Tracks/Artists/Releases/Virtual Releases tabs, KPI cards
  (catalog report values), list/inspector split with the first row selected, and
  a Track inspector preview.
- Track detail: tabbed Overview / Curation / Quality / Locks / Assets, hero with
  cover placeholder, status and preview; editorial actions and artwork panel.
- Accounts: KPI cards, search toolbar, selected-account inspector, compact
  invitation lifecycle list, corrected listener guidance.
- Jobs: five server-reported KPI cards (Queued, Running, Failed, Retrying,
  Cancel requested).
- Inbound: split directory browser with breadcrumb, parent-directory action and
  a selected-directory inspector (volume, relative path, entry count and
  configure-ingest action).
- Appearance: table density (Comfortable/Compact) beside theme mode.
- Pre-paint theme bootstrap: the dev document referenced `theme-init.js` and the
  brand asset through a double `/admin/admin/…` path; absolute asset paths now
  build to `/admin/theme-init.js` and `/admin/brand/…` in both dev and the built
  image, so the persisted theme is applied before first paint and the browser no
  longer logs a resource error.
- Contract-related reconciliation: the mockup’s list columns that need data the
  API does not publish (Artist/Release context per row, per-row media state) are
  not fabricated. The list shows only returned fields; the inspector enriches
  the selected row through `getTrack`.

Evidence screenshots: `manifest.json` and the PNG files in this directory
(1440×1080, light and dark). They were captured from the Admin UI source against
the deterministic test fixture API, not from production data.

## Verification summary

| Check | Literal result |
|---|---|
| `npm --prefix admin-ui run gate` | exit 0 (format, lint, typecheck, contract, version, secrets, licenses, deps, unit, build) |
| `python3 admin-ui/scripts/do-prechecks.py` | PASS — every executed check; 40 Playwright tests passed |
| `npx playwright test` (admin-ui) | 40 passed |
| `node tests/visual/sweep.mjs` | 0 failing routes of 60 (no page errors, no failed resources) |
| `python3 scripts/do-prechecks.py` (API) | PASS with gaps: 28 passed, 0 failed, 8 skipped because `MELODEE_TEST_DATABASE_URL` was unset |
| `make -C api test-ingest` | 36 passed, 1 skipped |
| `bash api/scripts/dev-db.sh run --test auto_ingest` | 2 passed |
| `make contracts-check` | PASS: every consumer byte-identical |
| `make versions` | PASS |
| `make test` | 91 distribution tests passed |
| `make check` | PASS — distribution checks plus all four component gates. The API component gate ran 36/36 checks with a disposable database; the aggregate admin-ui gate skips e2e by design, so the full admin prechecks were run separately (above). |
| Real dev stack ingestion | API `healthz`/`readyz` OK; 10/10 real test releases ingested; open review created for the incomplete synthetic source |
| Real dev stack stream | `GET /api/v1/tracks/{id}/stream?...` with a range returned `206`, `audio/mpeg`, `content-range: bytes 0-1023/9718110`; the selected Track’s `preferredAsset.playable` was `true` and `streamUrl` was returned |

Not proven here: authenticated real-browser verification of the new Admin UI
against the owner’s live dev session (the deterministic browser suite covers the
same routes and states), real corpus/NAS/provider qualification, independent
security review, publication or deployment.
