# S1 — Canonical vertical slice exit record

**Status:** PARTIAL. S1-01 through S1-06 are VERIFIED at packet scope. S1-06's
CLI-owned C3/flagship proof ran against a real disposable API, PostgreSQL and
Storage Volume with synthetic media; the API owner reviewed it and added the
missing full Virtual Release and explicit preferred-media policy evidence.
Real-corpus/NAS/device, client playback and production-auth qualification remain
open.

This is an evidence gate, not a production-ready declaration. Qualification
limits are listed explicitly.

## Exit criteria and evidence

| Criterion | Result | Evidence |
|---|---|---|
| Original Release ingested with canonical identities | Met in synthetic integration | `suite:ingest` `original_reissue_delta_and_virtual_release_are_canonical_and_idempotent` (S1-04) |
| Equivalent later source reuses identities/audio | Met | Same test: reimport commits zero new Tracks/assets/memberships; terminal `equivalent_reused` |
| Three delta Tracks augment the canonical Release | Met | CLI flagship: exactly 3 eligible studio additions; 10 originals reused with unchanged IDs/favorites |
| Virtual Release with 15 owned + 3 exclusives and absent originals | Met (server) | `virtual_release_reuses_fifteen_tracks_and_three_exclusives_without_copies`: 18 memberships/distinct Tracks, no copies; CLI proof inspects a reduced 10+2 view of the same mechanism |
| Stable IDs and favorites across replacement | Met | S1-01 database tests; API favorite tests use canonical Track ids |
| No duplicate audio or identities under retry/concurrency | Met | Exact-byte reuse test and concurrent ingest convergence test |
| Correct committed effect counts | Met | Effect counters asserted for original/reimport/reissue/virtual; capture one-effect replay |
| Streaming and search available on commit | Met (server + CLI search) | `suite:api_v1` browse/search/detail, direct range streaming, conditional reads, immutable revision; CLI search/live checks. CLI playback is not implemented, so client playback is not claimed |
| Recover failure windows | Met | Publication-before-commit crash test; retry/fencing; upstream crash-recovery test executed by the CLI live harness |
| Real authorized client/CLI proof | Met at synthetic disposable scope | CLI 22/22 checks over HTTP against a real API/PostgreSQL/Volume; no real corpus/NAS/device/production auth |
| Measured timings and storage footprint | Met at synthetic scope | CLI report: 52 commands 0.004–0.022 s, DB 13.2 MB, media 0.77 MB, API ~22.5 MiB RSS; not real-corpus scale |

## Acceptance coverage at this exit

* A01/A02: native terminology and structured featured billing (API DTOs, credit
  parser and featured-billing integration test).
* A04/A05/A08/A11/A25–A27/A55–A59/A66–A68: covered at synthetic scope by the
  ingestion suites plus the CLI flagship proof and the added full A05 test; A26
  crash windows covered at publication/commit boundary. Preferred-media switch
  is an explicit capability-gated accepted operation; automatic upgrades remain
  disabled.
* A12–A14/A33/A35/A40/A67/A71 (scope): API browse/search/stream/favorite/play
  contract covered in-process; real clients and production auth are S3/S5.
* Not covered here: real corpus, real providers, real devices/clients, MQS
  calibration/assessment persistence (V24), preferred-upgrade policy (V23),
  editorial conditional mutations and lock workflows (S2-01).

## Gate

The full candidate gate is quoted in
[IMPLEMENTATION-STATUS.md](../../IMPLEMENTATION-STATUS.md): 30 checks, 30 passed,
0 failed, 0 skipped.

## What must happen next

1. Move real-resource qualification forward: real corpus/NAS/device, client
   playback and production auth (S3). Update the CLI OpenAPI pin to 1.0.1
   (`5da23e…`) in the CLI repository; this repository will not modify it.
2. Before any external exposure, close S3 auth enrollment/security work (V06–V07)
   and the independent security review.
3. Before real-corpus ingestion, close V14 policy thresholds, V23 calibration and
   the remaining V22/V24 evidence.
