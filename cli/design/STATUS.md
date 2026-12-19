# Implementation status

Snapshot: 2026-12-12, native API pin `1.7.0` feature candidate (234 paths / 287
operations / 126 administrative operations / 363 schemas). Distribution `1.7.0`
images are published with the digests in `../../versions.lock.json`; the CLI
container image is published, while native CLI archives remain unpublished and
unsigned. The recorded live qualification used the `v1.0.0` baseline; live
re-qualification against `1.7.0` is pending, so the qualification rows below are
historical, not a claim about the current pin. Never reset this ledger on
continuation; update it with actual evidence.

Legend: **Verified** means deterministic tests plus the complete gate passed on
the owner host. Real-service qualification is called out separately. C3–C6 were
additionally qualified against a clean disposable real API at the exact v1.0.0
tag; re-qualification against the `1.7.0` candidate is pending. C7 x86_64
packaging is verified, ARM64 runtime is external.

| Packet | Implementation | Automated verification | Real-world qualification | Next action |
|---|---|---|---|---|
| C0 | Source; reviewed `Cargo.lock`; dependency/licence/source/advisory policy | **VERIFIED** — full gate PASS; see [VERIFICATION](evidence/VERIFICATION.md) | n/a | Keep lock and gate current |
| C1 | Profiles, overrides, output, bounded liveness, doctor, completion | **VERIFIED** — config locking, timeout, redirect, size, MIME, CSV/terminal tests | Covered by the live harness | None |
| C2A | Local playlist/concert drafts and bounded structural inspection | **VERIFIED** — traversal/duplicate/symlink/size tests | Synthetic fixtures | None |
| C2B | Schema-1 `legacy verify`: manifest checksums/counts, row schema, evidence links | **VERIFIED** — 11 dedicated tests; gate PASS | Qualified read-only against the authoritative archive | Retained; server apply is C5 |
| C3 | Pinned OpenAPI `1.7.0` candidate (live-qualified baseline 1.0.0); typed client; health/status/capabilities, search, browse/inspect, artwork, favorites | **VERIFIED** — C3 mock/unit tests; full gate `17/17` PASS on the 1.7.0 re-pin (writable `CARGO_HOME`/`CCACHE_DIR`) | **QUALIFIED** — 45/45 disposable live checks at the 1.0.0 baseline incl. served bytes/version/ETag; [C3-IMPLEMENTATION](evidence/C3-IMPLEMENTATION.md). 1.7.0 re-qualification pending | Re-run the live suite against the 1.7.0 pin |
| C4 | Device automation login, magic-link native session, rotation, encrypted Linux OS store, status/refresh/logout, account security | **VERIFIED** — unit/mock tests; full gate PASS | **QUALIFIED (disposable)** — device + loopback-SMTP magic link + storage/refresh/logout; browser Auth UI/security review external; [C4-AUTH](evidence/C4-AUTH.md) | External Auth UI/S3-05 review |
| C5 | MQL, static/dynamic/concert playlists, listener facts/preferences/genres/autoplay, history/statistics, portability, shares, notifications | **VERIFIED** — 14 C5 mock tests + unit; full gate PASS | **QUALIFIED (disposable)** — all C5 checks PASS with synthetic media/state; [C5-LISTENER-STATE](evidence/C5-LISTENER-STATE.md) | Real S6-04 import remains upstream HOLD |
| C6 | All 126 admin operations: reports/CSV/completeness/missing-artwork, jobs/schedules/inventory/SSE/drop-janitor, storage, catalog/review evidence/corrections/legacy/quality/Track-and-Artist merges/genres/edits/credits/tags/vocabulary, artwork/owner-artworks, providers, accounts/capabilities/sessions/invitations, configuration/Doctor/now-playing/mail-diagnostics, notifications, metrics, typed dispatch | **VERIFIED** — 26 C6 mock tests, coverage tests, generated 126-row matrix; full gate `17/17` PASS on the 1.7.0 re-pin (writable `CARGO_HOME`/`CCACHE_DIR`) | **QUALIFIED (disposable)** at the v1.0.0 baseline; the nine operations added in `498505d` (configuration, Doctor, both missing-artwork reports, review bulk-delete and the four Artist merge commands) are mock-verified only; [C6-ADMIN](evidence/C6-ADMIN.md), [coverage](C6-COVERAGE.md) | Real-scale/provider queues and 1.7.0 live re-qualification external |
| C7 | CalVer metadata, deterministic source/binary archives, checksums, five completions, install/upgrade/rollback, CI, signing preparation | **VERIFIED** — version + packaging checks in gate; packaged x86_64 binary executed | **PARTIAL** — Linux x86_64 qualified; ARM64 runtime unavailable; signing/publication not performed; [C7-RELEASE](evidence/C7-RELEASE.md) | ARM64 hardware qualification; owner-authorized release |
| C8 | Offline sidecar diagnostics and parser/validation/scan companions (ADR-0097) | **VERIFIED** — 33 shared-crate tests, 9 executable process tests, shared crate checks in the CLI gate and extracted-source-archive build; final gate evidence in [metadata evidence](../../design/evidence/metadata-discovery/README.md) | Reviewed supplied EAC/XLD layouts and synthetic release scenarios; private collections and unrecorded versions unqualified | Keep EAC/XLD version evidence current; full automatic canonical-document staging belongs to API C9 follow-up |

## Evidence

- [VERIFICATION](evidence/VERIFICATION.md) — commands, literal gate verdict, test
  counts, warnings and scope.
- [COMPLETION-AUDIT](evidence/COMPLETION-AUDIT.md) — master C0–C7 audit.
- [C3-LIVE](evidence/C3-LIVE.md) and [report](evidence/C3-LIVE-REPORT.json) — 45/45
  disposable qualification.
- [C3-IMPLEMENTATION](evidence/C3-IMPLEMENTATION.md), [C4-AUTH](evidence/C4-AUTH.md),
  [C5-LISTENER-STATE](evidence/C5-LISTENER-STATE.md), [C6-ADMIN](evidence/C6-ADMIN.md),
  [C7-RELEASE](evidence/C7-RELEASE.md).
- [C6 coverage](C6-COVERAGE.md) — all 126 administrative operations.
- [CONTRACT-AUDIT-1.0.0](evidence/CONTRACT-AUDIT-1.0.0.md) and
  [1.6.2→1.0.0 diff](evidence/OPENAPI-1.6.2-TO-1.0.0.md) — provenance and delta.
- [OPERATION-COUNT-RECONCILIATION](evidence/OPERATION-COUNT-RECONCILIATION.md) —
  definitive 76-operation definition.
- [SECURITY-REVIEW](evidence/SECURITY-REVIEW.md) — bounds, credential families and
  residual risks.
- [C2B-LEGACY](evidence/C2B-LEGACY.md) / [LEGACY-SCHEMA-1](evidence/LEGACY-SCHEMA-1.md)
  — historical archive verification.
- [S1-06-CLI-PROOF](evidence/S1-06-CLI-PROOF.md) — flagship mapping.
- [Pinned OpenAPI artifact](../contracts/openapi/v1/openapi.json) and
  [provenance](../contracts/openapi/README.md).

## Session handoff log

| Date | Result |
|---|---|
| 2026-12-12 contract/docs refresh | Re-pinned the vendored artifact to the `1.7.0` feature candidate (234/287/126/363; SHA-256 `f7e61d55…c589156e`), regenerated the operation catalog, and fixed the generated scope map to classify `/api/v1/admin/artist-merges` as `catalog.admin.read` (matching the API route policy). Added the missing ADR-0074 Artist merge commands (`artist merge-preview`, one-way `artist merge` with `--mappings-file FILE`, `artist merges`/`artist merge-show`) so every administrative operation has a named command; removed the duplicate top-level aliases and added a mock test. Aligned `melodee --version` with the pin and added a drift test. Refreshed the README, command/administration/configuration/installation/development guides, contract summaries, release metadata and the live-harness pin. Full gate: `17 checks: 17 passed, 0 failed, 0 skipped, 0 compiler warning(s)`, `RESULT: PASS` (run with writable `CARGO_HOME` and `CCACHE_DIR`; the default advisory DB and ccache paths are read-only in this environment). No upstream, production, push, release or deploy change occurred; the work is committed at `498505d`, and no release or component tag was created. |
| 2026-12-02 compat/CLI | Re-pinned the CLI to the committed 160-path/184-operation `1.0.1` artifact (`bb0e2189…c09`, 443,615 bytes) and aligned the generated scope map with the API: provider circuits use `providers.read|write`, the job collection uses `operations.read`, and playlists/MQL/history/notifications/shares/user-state use `listener.read|write`; `capabilities` no longer advertises those listener routes as session-only. Added credential-store preflight before one-time device/magic-link approval and in `doctor`; the packaged Debian layer rejects interactive login with exit 3 before any network request, while native Linux `systemd-creds 256+` passes a real encrypt/decrypt preflight. Added launcher CA support (`MELODEE_CA_FILE`/`MELODEE_CA_BUNDLE`, read-only mount, one validated bundle, certificates only) and proved with a local CA-signed endpoint that the correct CA succeeds while wrong CA, wrong hostname and untrusted certificates fail with verification enabled. A real disposable API journey exercised status/doctor/capabilities/search/browse/show/playlists/state/admin jobs/providers plus 401/403/expired-denial and device-flow start. Implemented the 13 new administrative command families (account invitations, catalog artist/release/track edits and credits, editing vocabulary, merge journal, owner artworks, storage asset detail) plus non-administrative `artist show` and `auth accept-invitation`, with real API calls, confirmation gates, private one-time-token files and positive/negative mock tests. CLI gate at `ac886a26…` (174/199/89/245): `17 checks: 17 passed, 0 failed`, `RESULT: PASS`. |
| 2026-12-01 1.0.1 | Re-pinned the vendored artifact to the `1.0.1` remediation candidate (upstream commit `0267c458…`, SHA-256 `9241a9ab…`, 440,301 bytes; surface unchanged at 159/183/76/214). Updated the contract constants, generated catalog, drift checks, release metadata, live-harness pin and current docs; adopted opaque composite public-share cursors and the bounded playback window. Unit/mock tests, `check-openapi.py`, `generate-openapi-client.py --check` and `release-version.py --check` pass. Live qualification against 1.0.1 remains pending; the recorded 45/45 run used 1.0.0. |
| 2026-11-30 v1.0.0 | Verified tag `v1.0.0` (annotated `ab66dfc2…` → commit `f77dba9e…`) and artifact SHA-256 `98abbf13…`; vendored the exact tag, regenerated the 183-operation catalog, removed the 1.6.2 pin assumptions, and re-pinned compatibility to 1.0.0 with no downgrade bypass. Implemented the full C5 surface, 14 additional admin operations (76 total), account-security/automation/compatibility commands, CalVer `2026.11.0-rc.1`, deterministic packaging/CI/signing preparation, and updated docs/evidence. Full gate and **45/45** live checks passed against the exact v1.0.0 API with synthetic media/state and loopback SMTP. ARM64 runtime, browser Auth UI/security review, real-scale and publication remain external. |

No upstream, production, push, release, deploy or tag change occurred. `HEAD` is
`498505d`; changes are left for owner/repository-server review.
