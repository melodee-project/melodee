# Disposable real-service qualification harness

`scripts/c3/live.py` is the reproducible real-service qualification, separate
from the fast test cycle and the ordinary quality gate. The latest corrective run
against a clean export of the **1.1.0** working tree passed **45/45 checks**; its
sanitized report is
[C3-LIVE-REPORT-1.1.0.json](C3-LIVE-REPORT-1.1.0.json). The earlier
[C3-LIVE-REPORT.json](C3-LIVE-REPORT.json) is retained as history.

## What it does

1. Resolves the exact release ref (`git rev-parse v1.0.0^{}` by default; never a
   dirty working tree) and archives that commit into a temporary directory.
2. Verifies the archived `openapi/v1/openapi.json` SHA-256 against the CLI pin
   (`f31cca80…a28d`, contract `1.1.0`).
3. Builds the real `melodee-api` binary and a temporary fixture helper from that
   archive. The helper uses the upstream ingestion pipeline only to prepare
   synthetic 35-second MP3s; the CLI has no database access. An optional build
   cache speeds iteration; the exact source is still archived and verified.
4. Creates an isolated PostgreSQL cluster under a temporary directory, applies
   migrations, registers two temporary Storage Volumes and seeds synthetic media.
5. Starts the actual API with the documented disposable automation credential,
   a loopback provider-artwork host and a loopback plaintext SMTP sink (allowed
   only for loopback).
6. Drives the compiled CLI over HTTP only:
   - **system/contract** — liveness, status, capabilities, served OpenAPI bytes,
     version header and ETag;
   - **C3** — quoted/Unicode/search, pagination bounds, Release/Track inspection,
     favorites (add/remove/idempotency/concurrency), account isolation, preferred
     media, scope denial, missing/unknown/revoked credentials, unavailable and
     malformed/incompatible servers;
   - **C4** — real device logins with approval/denial/expiry/slow-down/replay,
     absolute verification URI and consent details, encrypted per-profile
     storage, status, logout; plus a real magic-link login through the SMTP sink
     and the native interactive session;
   - **C5** — server MQL registry/validation/execution/pagination; static,
     dynamic and concert playlists; repeated occurrences, moves, full order,
     revision conflicts, export/snapshot, create/append/replace import with replay;
     independent favorite/rating/dislike; preferences/genre exclusions/autoplay;
     idempotent play reporting, qualified history/recent/statistics; synthetic
     user-state export digest verification, preview, revision-bound apply,
     conflicts and unresolved reference resolution; public share create/view/
     revoke; notifications/subscriptions; automation and compatibility credential
     issue/revoke; session refresh and logout;
   - **C6** — reports/CSV/snapshots, job controls/schedules/job inventory/SSE/
     retry/cancel/progress, native ingest and normalize enqueue, two-volume moves
     and quarantine, catalog locks/alias/classification/review evidence/
     corrections/legacy/quality/merge-split/editorial genres, raw artwork upload/
     fetch/prune/variants/ETag/304, provider circuits, account lifecycle and
     capabilities/sessions, storage asset/inbound inventory, metrics and
     notification delivery, scope/capability authorization.
7. Runs upstream server-side S1-06 tests as separate evidence.
8. Measures CLI latency, database/media size, API RSS, artwork-variant resources
   and cleanup, then removes the disposable environment.

## Latest result (one complete run, v1.0.0)

- **45/45 checks PASS**, including all C5 listener-state and account-security
  checks, all independently executable C6 administrative operations, and the
  upstream server tests.
- C5 observed: 18 MQL registry fields, 2-item MQL pages, 2 stable repeated
  playlist occurrences, 13 evaluated dynamic results, create/append/replace
  import with `replayed: true`, independent listener facts, a qualified play
  (history/statistics), verified export digest, completed apply, resolved
  unresolved reference, share recipient view and revocation, and working session
  refresh/logout.
- Resource observations: 280 CLI commands (mean 0.23 s, max 0.82 s), API RSS
  about 35 MiB, synthetic media about 26 MiB, artwork variant 3,247 bytes at
  15,912 KiB peak child RSS.

## Requirements

Linux with `ffmpeg`, `ffprobe`, `fpcalc`, PostgreSQL server binaries (`initdb`,
`pg_ctl`, `createdb`, `psql`), `git`, `systemd-creds` 256+ (C4 storage), and a
Cargo registry cache/network for the clean build. A failed prerequisite is a
failure, not a skip. `--api-ref` may name a different committed development ref
for iteration; final qualification uses `v1.0.0`.

## Limitations

This is not production authentication or a real-corpus qualification. C4 approval
uses an upstream-issued recent test session because the browser Auth UI is not
part of the disposable service; the magic-link path uses a loopback SMTP sink.
Expiry is exercised by forcing the disposable server timestamp, not by waiting
the full interval. Storage qualification is Linux + systemd-creds 256+ only. The
two-volume and provider-host fixtures are loopback and synthetic; real
NAS/container mount loss, real provider hosts and the 600K-track catalog remain
external. No real historical archive is applied. ARM64 runtime, real browser
Auth UI, named compatibility clients and independent security review remain
outstanding.
