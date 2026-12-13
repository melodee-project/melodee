# Disposable qualification evidence — remediation branch

> **Historical evidence (2026-12-01, `work/audit-remediation-102`).** This page
> records a past local, disposable qualification run when the lock was `starter`
> with no image pins. It is retained as history and is not the current
> distribution status. The current `versions.lock.json` is `candidate` with all
> six images pinned and the first-party images published; production
> qualification is still outstanding. Do not read the pins, counts or versions
> below as current.

All results below are from **local, disposable** qualification on
`work/audit-remediation-102` at source revision `b07b9d7` **plus a dirty
working tree**. The four first-party images were built from immutable copied
snapshots of the component directories and deployed by image ID. **Nothing was
published, pushed, tagged or released.** The distribution lock remains `starter`
with no image pins. Nothing here is production qualification.

- Run: `qa-20261201-1` (local only; raw workspace is `dev/qualification/qa-20261201-1`, git-ignored)
- Compose project: `melodee-qual-1201-1`; restored project `melodee-qual-1201-1-r`
- Host: Linux x86_64, Docker 29.9.3, Compose 5.8.0; PostgreSQL `17.6 (Debian 17.6-2.pgdg12+1)`
- Ports: `127.0.0.1:18443` HTTPS, `127.0.0.1:18025` Mailpit (disposable)
- Synthetic media only (`scripts/dev_fixtures.py`, 45 s tracks for qualified play events)

## Local candidate identity (built, not published)

`python3 scripts/candidate.py verify --manifest .../candidate.json` →

```text
PASS: 4 local artifacts match their recorded ID, labels and source digest (dirty local candidate, not published).
```

| Component | Local tag | Image ID | Build snapshot SHA-256 |
| --- | --- | --- | --- |
| api | `melodee-qual/qa-20261201-1/api:local` | `sha256:31d4a3610268a23d630dc15a965a21df6973cd78196d5dff03f7cf4b4d5abdc4` | `sha256:7cc402f8f4d19e4c739f1d2f1efcdbc94f9cac10f6145561f46cd9b2f5f40204` |
| admin-ui | `.../admin-ui:local` | `sha256:8db57f9cde19f44bbefdd0b6b2d95eb3dc9bcc731b05b8bd851807c2a85a0c4a` | `sha256:11a8f8d4b83a70974df3c5c1029a542482fbcfd251e3fa24114a19d71a1140d2` |
| auth-ui | `.../auth-ui:local` | `sha256:9e21008bc6ae9b6fbf537cf82b8a8b0a1d67313911ecfe6250484b7c6f35a99a` | `sha256:3323d87584bd1ce4842e1be90f1e1d1f68b355567ab8c2203ba96cf17f76b3f0` |
| cli | `.../cli:local` | `sha256:2d78a58027df591ba009f9d767877744735043f8b3f897c1e933f0a3504ae445` | `sha256:3831ee668e3708f80bd245a947ab81486b8655752e870349c7dac1bf65dc7852` |

The build copies the component tree to an immutable snapshot, hashes the exact
snapshot files, builds from that snapshot and records the digest in image labels
and the manifest. `releaseCandidate=false` because the source tree was dirty;
this is a local candidate, not a release candidate. Reproduce on a clean commit
with `--require-clean` for a release-eligible local artifact.

## First run from empty database and storage

```text
PASS empty PostgreSQL 17 disposable cluster is healthy
PASS migrations applied: 64 ledger rows, max version 71
PASS candidate API reports schema current before first start
melodee-api storage: volume 01a23542-9110-738e-bf46-54e78fcfb4c9 newly registered
PASS storage registration is idempotent and preserves the on-disk identity
PASS a mismatched volume marker is refused and the original identity is retained
PASS readiness after first run: {"status":"ready","checks":{"database":"ok","storage":"ok"}}
PASS exactly one Storage Volume is registered in the empty database
PASS supported provider configuration reached the running API container
```

Storage permissions: `./data/library` and inbound mode `2770`, group
`MELODEE_STORAGE_GID`; the API container is non-root and joins the group. A
container-identity write probe ran before migration. No SQL or manual Compose
step was needed for registration.

Topology limitation: this first-run path was executed on the disposable **dev
topology** (same API image, storage registration command, non-root API and
group-sharing config) because the release topology has no Mailpit for browser
first-admin. The production `compose.yaml` render was validated separately and
its non-superuser `melodee_app` role applied the full schema in the extension
test, but a **full production-topology first install from published digests was
not run** — no published images exist. That remains the D-01 external blocker.

Provider wiring checked on the running API container:
`MELODEE_ARTWORK_PROVIDER_HOSTS=coverartarchive.org,musicbrainz.org` and
`MELODEE_AUTH_BROWSER_RETURN_URL=https://<run-host>:18443/admin/` were present in
the deployed container. A second disposable API container was started with the
full supported provider set (artwork hosts, browser return URL, WebAuthn AAGUID,
Telegram token/chat/severity/events/rate/base, Google redirect) and its
`/healthz` returned `{"status":"ok","service":"melodee-api","version":"1.0.1"}`,
proving the candidate accepts them at runtime. Malformed/forbidden values are
rejected by the distribution allowlist (`scripts/system.py` and
`tests/test_system.py`); the API's own parser is more permissive for a direct
environment bypass, which is not a supported deployment path. Real Telegram/SMTP
delivery, Google sign-in and provider artwork fetches were **not** exercised.

## Integrated product checks (browser + CLI + API + worker)

`python3 scripts/dev_verify.py` against the isolated stack: **39/39 checks
passed**, including first-admin bootstrap, magic-link sign-in, real browser
Admin UI, CLI authentication/capability/volume listing/search, ingest jobs,
catalog/search, artwork derivative, ranged streaming, duplicate detection and
persistence across stop/start. The served contract matched the authoritative
1.0.1 artifact byte-for-byte (`ac886a264ca0…` at capture time).

## Coherent backup and restore into a fresh environment

Recovery point: `melodee-recovery-point/1`, status `complete`, 21 artifacts,
schema `{applied: 64, maxVersion: 71, serverVersion: 17.6 …}`, volume marker
`volume_id=01a23542-9110-738e-bf46-54e78fcfb4c9`. The API writer was stopped and
confirmed stopped before `pg_dump`; the point contains the database dump, API
identity volume, library/artwork/protected objects and the marker, configuration
(TLS, candidate manifest, env), and per-artifact SHA-256. A separate copied
`offhost/backup2` directory was re-verified with the operator tool:

```text
PASS recovery point verified: 21 artifacts, schema {...}, volume volume_id=01a23542-...
```

Restore ran into **new Compose project `melodee-qual-1201-1-r`, new containers,
new named volumes, new PostgreSQL, new host paths and a new database password**;
the origin hostname/port and TLS identity were preserved so session/passkey
origin semantics were not silently changed. Literal results:

```text
PASS corrupt dump is refused: artifact size changed: database.dump
PASS incomplete recovery point is refused: recovery point is marked incomplete; refusing to use it
PASS database restored with pg_restore into a fresh database
PASS API identity state and media/artwork/protected-object volume restored
PASS restored readiness: {"status":"ready","checks":{"database":"ok","storage":"ok"}}
PASS restored schema is compatible and current
PASS restored account access with the pre-loss bearer token
PASS favorites, rating, playlist and history restored (history events=2)
PASS row-level catalog/listener state matches the source exactly: {'artists':'3','releases':'2','tracks':'6','favorites':'1','ratings':'1','playlists':'2','playlist_entries':'2','listening_events':'2'}
PASS registered Storage Volume identity and on-disk marker match
PASS full media bytes match the pre-loss SHA-256 (feff2400674e…)
PASS ranged playback: HTTP 206, 1024 bytes, content-range=not emitted by the edge
PASS artwork derivative bytes match the pre-loss hash
PASS the source recovery point is byte-identical after restore
```

Limits: one synthetic 6-track/2-release library (16 MB archive) is **not** a
scale or recovery-time claim. The independent copy was on the same host; off-host
transfer/encryption is an operator responsibility (the procedure documents it).

## Upgrade, compatibility and interrupted migration

```text
PASS a fresh schema copy applies the candidate migration set and verifies current
PASS schema-incompatible binary refused before any migration: melodee-api migrate:
     the database has migration 9999, which this binary does not contain;
     refusing to run a downgrade
PASS migration waited on the conflicting lock after 1.16s (measured, disposable 17.6 cluster)
PASS interrupted migration left a determinable pre-migration state
     (ledger row and index both absent)
PASS restart/resume applied the migration and the schema now checks current
```

The migration was SIGKILLed while waiting on a conflicting `ACCESS EXCLUSIVE`
lock; its transaction rolled back (no ledger row, no partial index) and a
restart applied it cleanly. There is no published prior candidate, so the
pending-migration path re-applied embedded migration `0057`; this is **not**
presented as a previous-to-next release upgrade.

## Large-table locking and extension privileges (PostgreSQL 17)

```text
PASS synthetic listening_event rows inserted: 200002 (stated size; not production scale)
PASS index migration on 200002 rows completed in 2.58s; database size 120 MB -> 140 MB
PASS index present and ledger current after the measured migration
pg_trgm extension present in the migrated database: pg_trgm
PASS non-superuser database owner role melodee_runtime applied pg_trgm and the full schema
PASS insufficient privilege fails closed before schema creation:
     permission denied for schema public
```

The only extension required is `pg_trgm` (trusted in PostgreSQL 17), which a
non-superuser database owner can create. 200,002 rows / 2.58 s is a small,
stated synthetic measurement, not a production catalog estimate.

## Browser journeys and accessibility

- `scripts/dev_verify.py`: **39/39**, including real Chromium magic-link/passkey
  sign-in and Admin UI load; `scripts/dev_browser.mjs` checks all passed inside it.
- `scripts/dev_auth_boundary.mjs` against the restored stack: **54/54 anonymous
  protected-route redirects passed**, along with redirect-shell absence, branding,
  continuation sanitisation and the corrected no-external-requests check (the
  harness now compares the configured hostname instead of hard-coded
  `melodee.localhost`). It did **not** complete:
  - `only enabled methods are shown` failed for both light and dark themes on the
    restored login page (the check expects both email and passkey entries);
  - the first magic-link request after repeated qualification attempts did not
    show the "If that address can sign in" state within 15 s, so passkey
    enrollment, logout/Back, API-outage, non-admin and revoked-session sections
    did not run.
  This is reported as a partial boundary run, not a pass. The isolated run log is
  the raw evidence; no UI source was edited by this owner.
- `scripts/a11y_audit.mjs` (axe-core WCAG 2 A/AA + keyboard/zoom), literal
  summary: `{"total":24,"passed":15,"failed":9,"seriousOrCriticalViolations":2}`.
  Findings: two serious axe results were reported on the **initial capture of
  `about:blank`** (`document-title`, `html-has-lang`) — a harness ordering bug,
  not product evidence: the built Auth UI `index.html` contains
  `<html lang="en">` and `<title>Melodee account access</title>`, and the audit
  script now navigates before running axe. The 9 px "overflow" figure below was
  `scrollWidth - clientWidth`, which includes the normal vertical scrollbar
  gutter; the metric now compares with `window.innerWidth`. Treat these two
  measurements as methodology findings, not confirmed UI defects. Findings that
  still need a re-run with the corrected script: 320 CSS px overflow on
  `/admin/library/tracks`, `/admin/operations/jobs`, `/admin/storage/volumes` and
  `/admin/access/accounts`; missing visible focus indication on some tab stops
  (1/8 tracks, 4/8 jobs, 1/8 volumes); and no safe invite/add/create dialog
  trigger exposed on Accounts, so step-up/destructive dialog focus was not
  exercised. 200%/400% browser zoom was **not** measured; only the equivalent
  320 CSS px layout width. These are **reported UI findings or unverified
  measurements**; no UI source was edited by this distribution owner. axe-core
  alone does not establish WCAG conformance.

## Replay and identity

Source: revision `b07b9d7`, worktree dirty (55/46/44/22 changed paths per
component at build). Replay on a clean checkout for release policy:

```sh
python3 scripts/candidate.py build --prefix melodee-qual/replay --out /tmp/replay --require-clean
python3 scripts/candidate.py verify --manifest /tmp/replay/candidate.json --strict
python3 scripts/qualification.py prepare --run replay-1 --require-clean
python3 scripts/qualification.py firstrun --run replay-1
python3 scripts/qualification.py backup   --run replay-1
python3 scripts/qualification.py restore  --run replay-1 --backup <offhost copy>
python3 scripts/qualification.py upgrade  --run replay-1
python3 scripts/qualification.py migrations --run replay-1 --backup <offhost copy>
```

The deployed contract bytes matched `api/openapi/v1/openapi.json` (SHA-256
`ac886a264ca030062ed611ebb6aa88ae04eeb70ac8fcb2f64b6ca1df9abf9a8b` at capture).
Skipped/blocked: published digests, multi-architecture pulls, a clean hosted
install, owner NAS, screen reader/200–400% zoom, real provider delivery, and the
private security route (owner action). `nginx` was unavailable on this host, so
the root gate reported edge-routing/headers NOT RUN.

## Security-reporting route

GitHub Private Vulnerability Reporting is **disabled** for
`melodee-project/melodee` (`{"enabled":false}`). Enabling it is an owner GitHub
settings change and was not performed. See `design/evidence/security-reporting.md`.
