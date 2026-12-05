# ADR 0012 — Ingestion pipeline as built

**Status:** Proposed — as-built (reconstructed); owner review pending.
**Refines:** [ADR 0003](0003-storage-and-ingestion.md) (storage and ingestion) and
[ADR 0007](0007-quality-assessment.md) (MQS admission), both as amended; automatic
ingestion is governed by root [ADR 0004](../../../design/adr/0004-automatic-ingest.md).

> This is an as-built reconstruction, not a new decision. It records the
> ingestion behaviour implemented in the 1.1.0 candidate so future changes can
> be checked against it and drift is detectable. The governing decisions remain
> the records named above; where rationale below is inferred rather than on
> record, it is marked.

## Context

The API carries several accepted ingestion decisions (ADR 0003/0007, root
ADR 0004, `design/DECISIONS.md` D15–D20), but the implementation-level
behaviour accumulated across the DATA-08/11/16 remediation commits and the
auto-ingest feature was never consolidated into one record. This document
preserves what the pipeline actually does, citing its evidence.

## Decision (as-built behaviour)

### Pipeline stages

One Release input passes five stages (`src/ingest/pipeline.rs` module header):

1. **discover/ready** — create the operation and record Durability milestones;
2. **inspect** — verified media facts (`ffprobe` plus bounded decode);
3. **resolve** — conservative billing parsing, scoped Artist/Release/Track
   resolution and MQS admission with required facts;
4. **publish** — exact-byte reuse before any conversion, otherwise prepare and
   atomically publish through the storage boundary, then fingerprint evidence;
5. **commit** — Track, credits, asset, verified location, preferred reference
   and membership in one PostgreSQL transaction.

Identity, audio and membership are independent decisions. A required-field
failure becomes a durable review case and publishes nothing for that Track; it
never fabricates a title, year, Artist or Track (D18). Preferred-audio upgrades
are not performed automatically: the reference policy keeps the incumbent
until V23 calibration.

### Job lifecycle and fencing

Execution is wired as claim → milestone → capture → finish
(`src/ingest/mod.rs` module header):

- A job is claimed with the current limits and owner epoch; the claim
  milestone is recorded once (first write wins).
- Exactly one effect is committed per operation generation, then the job is
  completed under the same epoch. The `EffectId` is generated at claim time so
  retries are stable; a retry of the effect step with the same identity
  returns the existing effect and adds no counters.
- A transient failure finishes the attempt, requeues and bumps the epoch so a
  late worker result is fenced; a permanent failure fails the job.

Evidence: commits `0f8cf9c` (fence catalog commits, verify inbound sources;
DATA-08, DATA-16, 2026-12-02) and `add7e2f` (canonical identity ownership and
job attempt safety, 2026-12-02).

### Exact-byte reuse

Re-importing identical bytes reuses verified asset facts instead of
re-inspecting and re-converting (commit `5811eab`, DATA-11, 2026-12-02).

### Source inspection bounds

`src/ingest/source.rs` pins the bounded scan contract: at most 2,000 source
files, depth 3, 1,000 cue tracks, 2,000 playlist entries, 4,096 characters per
line and 256 KiB per sidecar. Accepted audio extensions are `mp3`, `flac`,
`m4a`, `ogg`, `opus`, `wav`; sidecar parsers cover CUE, NFO, M3U and SFV.
*Inferred:* the specific bound values keep scans deterministic and memory
bounded; the numbers themselves are not on record as owner choices.

### Automatic ingestion

The watcher scans every 60 seconds (`AUTO_INGEST_INTERVAL_MS` in
`src/store/auto_ingest.rs`) with the default drop directory `incoming`,
seeded once under a fixed advisory lock key. Scan discovery, enqueueing and
post-ingest consumption rules are governed by root ADR 0004 and
`design/STATUS.md` (2026-12-04): a watched directory is consumed only after
one Track has committed for every audio file discovered beneath it; review,
rejection and partial runs keep their source; a directory the service user
cannot write is kept and reported (`consumeReason=job.source.permission`).
Evidence: commits `f84fbd6` (2026-12-03), `51a1074` and `a559a9c` (2026-12-04).

## Evidence

- Source: `src/ingest/{mod,pipeline,source,cover}.rs`,
  `src/store/auto_ingest.rs`, `crates/melodee-domain/src/quality/`
  (admission, audio, metadata, policy, registry).
- Tests: `suite:ingest` (37 tests), `suite:media` (7), `suite:database` (87),
  `suite:auto_ingest` (3) as run by the API gate on 2026-12-04.
- Design: `design/architecture/04-ingestion-and-metadata.md`, ADR 0003/0007,
  root ADR 0004, `design/STATUS.md`.
- Commits: `0f8cf9c`, `5811eab`, `add7e2f`, `b8deec9`, `f84fbd6`, `51a1074`,
  `a559a9c`.

## Drift checks

A change to stage order, epoch/fencing semantics, effect identity, the source
bounds, the accepted audio extensions, the scan interval or the consumption
rules must update this record in the same change, or be explicitly rejected
against it.
