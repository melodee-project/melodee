# ADR 0004 — Automatic ingestion from reserved inbound drop directories

Status: accepted, 2026-08-10. The acceptance date predates the 2026-12-01
consolidation recorded in [ADR 0003](0003-single-repository-consolidation.md);
this record was committed to the consolidated repository with the feature
implementation on 2026-12-03. The original decision date is preserved as
recorded; see `design/STATUS.md`.

## Context

Ingestion was operator-submitted only: a signed-in administrator had to queue a
`JobKind::Ingest` job for every album directory, even though the storage layout
already reserves `/inbound` on every volume ("inbound drop directories"). The
owner wants the classic appliance behaviour: copy album folders into the volume's
inbound tree and have them appear in the catalog with no manual trigger.

## Decision

- Add a ninth job kind, `auto_ingest`, handled in-process by the existing
  worker. It is not a new pipeline: a scan resolves one registered volume and
  its inbound drop directory (default `incoming` under the inbound root,
  created when absent), finds release directories — directories containing at
  least one regular, non-hidden audio file the ingest pipeline accepts, not
  descended further, symlinked entries skipped, directory and entry counts
  bounded — and enqueues the existing manual `JobKind::Ingest` jobs for the
  new or changed ones. The existing
  ingest pipeline keeps all authority: validation, duplicate/metadata merge,
  fingerprints, artwork, waveform, MQS, catalog writes and job diagnostics.
- Reuse the schedule control plane with **zero contract change**. One
  `auto_ingest` schedule per active volume (payload: `action=scan`, `volume`,
  optional `dropDirectory`, optional `generation`), created automatically at
  first use (`ensure_default` seeding) and controlled through the existing
  `GET /api/v1/admin/job-schedules` endpoints: `schedule` controls when scans
  run, `paused` stops them, `run-due` scans immediately. No new HTTP endpoint,
  request body, response body or error code; the OpenAPI contract and its
  vendored copies are untouched.
- Change detection lives in a new table, `auto_ingest_album_state`, keyed by
  `(schedule_id, source_path)`. A directory is enqueued when its current
  content signature (path, size and modified time of every contained file,
  recursively) differs from the last scanned signature. Signature detection is
  time-based on purpose: the ingest pipeline's content hashes and exact-duplicate
  detection still run per track, so a re-scanned changed directory can never
  duplicate the catalog, and unchanged directories never re-run expensive work.
  Album state is deleted when its watcher is deleted, and an ingest job for a
  watched path that disappears is resolved with a re-scan instruction.
- The drop directory is always inbound-root-relative (`inbound` is the single
  staging root of every volume). Absolute paths, traversal components and
  symlinks in the drop directory are rejected with `job.argument.invalid` /
  `job.source.unsafe`; scanning anything outside inbound is impossible by
  construction, so the library tree can never be mass-scanned.
- The watcher consumes a watched directory once its ingestion is complete. After
  the ingest job has committed a Track count equal to the number of audio files
  the ingest pipeline would discover beneath the directory, the next scan moves
  the directory out of the drop tree into a hidden `.consumed` area and deletes
  it. The move is a rename followed by deletion, so the service user needs write
  access to the release directory tree: a cross-directory rename updates the
  moved directory's `..` entry, and deletion unlinks its entries. A directory
  the service user cannot write is left untouched and the scan records
  `consumeFailed` with an actionable `consumeReason` (for example
  `job.source.permission`); it is never partially deleted. A directory that
  moves successfully but whose contents cannot be deleted waits in `.consumed`
  and a bounded purge pass retries. Empty parent directories left by a consumed
  nested release are pruned. A directory whose ingest reported review cases,
  rejected files or a partial publication is left in the drop for the operator.
  The drop root itself is never consumed, because other pending releases may
  live directly inside it.
- The scan runs as a job kind like everything else: `job_type_control` limits
  it to one running scan at a time with a 120-second timeout, and every run
  writes an `ingest.auto.scan` operations-audit entry
  (`volume/dropDirectory/candidates/enqueued/skipped/removed/deferred/consumeFailed/consumeReason/purged`).
- Manual ingestion is unchanged and remains available; it still leaves its
  source in place because the operator selected that path explicitly.
- The consumed path's `auto_ingest_album_state` row is deleted once the
  directory leaves the drop, so a later re-drop of the same path is discovered
  and ingested again instead of being mistaken for unchanged scan state.

## Consequences

- Owners get "drop folders in, watch them appear": discovery latency is the
  schedule interval (default one minute), visible in the Admin UI schedule
  list, with normal ingest jobs (and their per-track diagnostics) underneath.
  The drop holds only pending work after ingestion completes.
- Consuming a release needs write access to the copied directory tree. The drop
  workflow must copy with group write (`umask 002`, `chmod -R g+rwX` with the
  storage group, or a default ACL that grants it); the dev launcher repairs its
  disposable drop tree on every start. A tree the service user cannot write is
  kept in the drop and reported, never partially deleted.
- Two tables (`auto_ingest_album_state`) and one migration (0076) plus seeding
  logic; no new secrets, ports, services, mounts or background processes.
- Signature-based detection is deliberately coarse; a file rewritten with the
  same size and timestamp inside one scan window is not detected until it
  changes further. This is acceptable because the authoritative duplicate
  detection is content-hash based inside the ingest pipeline.
- Deleting a volume's schedule removes its watcher state (cascade); pausing is
  the operator's tool for temporary stops.
