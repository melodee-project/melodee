# Composed-stack qualification — 2026-12-02 (round 3)

All services ran from locally built, immutable candidate images in a unique
disposable Compose project (`melodee-qual-102740`) with synthetic media. No owner
installation, real library, NAS, production credential or published artifact was
used. The tree was dirty; `candidate.json` therefore records
`releaseCandidate=false`.

## Local candidate build

`python3 scripts/qualification.py prepare --run corrective-r3c-102740` built and
recorded four local images from the exact source snapshots:

| Component | Source snapshot | Image ID |
|---|---|---|
| API | `sha256:83c3b593…d3fb` (246 files) | `sha256:34e2f97f…595f` |
| Admin UI | `sha256:31def295…47c8` (177 files) | see `candidate.json` |
| Auth UI | `sha256:d78b2723…5fd8` (190 files) | see `candidate.json` |
| CLI | `sha256:41de91e7…5adb` (128 files) | see `candidate.json` |

Nothing was pushed or published. The build refused to present itself as a
release candidate because the source tree is dirty.

## First run and integrated product checks

`python3 scripts/qualification.py firstrun --run …`:

- empty PostgreSQL 17 cluster healthy; 68 migration rows, max version 75
- `migrate --check --require-current` PASS
- supported `storage init` registered the volume; re-run idempotent; a
  mismatched foreign marker was refused and the original identity preserved
- `/readyz` reported `database=ok storage=ok`; exactly one volume registered
- provider configuration reached the actual API container
- synthetic fixture generation and integrated product verification:
  **40/40 checks passed** — HTTPS edge, contract 1.1.0 and pinned digest,
  bootstrap, virtual passkey enrollment/removal, Admin UI session, CLI token and
  catalog read, ingest jobs, duplicate ingestion, search, artwork upload and
  derivative, ranged streaming, restart persistence, media still streamable
- listener-state baseline: favorite, 5-star rating, playlist entry, play event
- baseline counts: `{"artists": 3, "releases": 2, "tracks": 6}`

## Real-browser accessibility (PROD-10)

`node scripts/a11y_audit.mjs` against the running stack (Playwright Chromium,
virtual authenticator, real Mailpit magic link):

- **27/27 checks passed; 0 serious/critical axe violations**
- 320 CSS px reflow, keyboard/focus, dialog Escape/focus restore, light and dark
  themes, accessible names, live regions

This is automated browser evidence, not a human screen-reader or OS
high-contrast qualification; those remain unqualified.

## Real-browser boundary journeys

`node scripts/dev_browser_boundaries.mjs` against the restored stack:

- **27/27 checks passed**
- includes `storage failure keeps diagnostics available` and
  `readiness recovers after storage permissions return` (permission failure and
  recovery on the disposable volume), Back invalidation, cold Artist/Track/
  Release/asset/playlist pages, job detail, recipient share, account readiness

## Backup and restore (PROD-19 local)

`qualification.py backup`:

- API writer stopped; coherent PostgreSQL dump (366,737 bytes)
- API identity state and library/artwork/protected objects archived
  (16,343,040 bytes)
- self-describing manifest: 68 applied migrations, max 75, PostgreSQL 17.6,
  registered volume identity
- an independent copy was retrieved and re-verified

`qualification.py restore` into a different project, volumes, paths and database
container:

- corrupt dump and incomplete recovery point refused before touching the target
- restored schema current; `/readyz` ready
- pre-loss bearer token authenticates
- favorites, rating, playlist and listening history restored
- exact row counts match (3 artists, 2 releases, 6 tracks, 1 favorite, 1 rating,
  1 playlist, 1 entry, 1 listening event)
- Storage Volume identity and on-disk marker match
- full media SHA-256 and artwork derivative hash match; ranged playback returns
  206/1024 bytes
- source recovery point byte-identical after restore

Limits: the “off-host” copy is an independent path on this host, not separate
infrastructure. No representative RTO/RPO, NAS, disk-full, mount-disappearance or
24-hour endurance run is claimed.

## Artifacts

- `candidate.json` — local image IDs and exact source snapshots
- `firstrun-baseline.json` — counts captured before backup
- `a11y-report.json` — 27 checks and axe results
- `browser-boundaries.json` — 27 real-browser checks
- `restore-qualification.json` — restore check list
- `listener-state.json` — seeded listener state

The disposable stacks are stopped/removed after evidence capture; no resource
from this run is reused by the owner.


## Addendum — clean real-browser sign-in check (r7)

A rebuilt candidate (`corrective-r7-104941`, Admin UI source
`sha256:cc1271dd…`, Auth UI `sha256:6cbda2c9…`) completed the full 40/40
first-run/browser flow again. The API log for the magic-link sign-in shows only
`POST /api/v1/auth/magic-links/confirm 200` and **no refresh replay**: the Admin
UI loaded with a usable session. An earlier probe that showed a 200/401 refresh
pair was traced to the probe navigating to `/admin/` a second time while the
first mount was refreshing; that was a harness artifact, not a product defect.
The two-application/Web-Locks-off matrix is still required, so SEC-07 remains
pending browser qualification.
