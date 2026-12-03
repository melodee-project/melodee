# Implementation status

Snapshot: 2026-12-01, native API pin `1.0.1` remediation candidate; the
recorded live qualification used the previous `v1.0.0` baseline. Source candidate with
owner-host automated verification and disposable live qualification; **not** a
production-qualified or published release. Never reset this ledger on
continuation; update it with actual evidence.

Legend: **Verified** means deterministic tests plus the complete gate passed on
the owner host. Real-service qualification is called out separately. C3–C6 were
additionally qualified against a clean disposable real API at the exact v1.0.0
tag; re-qualification against the `1.0.1` candidate is pending. C7 x86_64
packaging is verified, ARM64 runtime is external.

| Packet | Implementation | Automated verification | Real-world qualification | Next action |
|---|---|---|---|---|
| C0 | Source; reviewed `Cargo.lock`; dependency/licence/source/advisory policy | **VERIFIED** — full gate PASS; see [VERIFICATION](evidence/VERIFICATION.md) | n/a | Keep lock and gate current |
| C1 | Profiles, overrides, output, bounded liveness, doctor, completion | **VERIFIED** — config locking, timeout, redirect, size, MIME, CSV/terminal tests | Covered by the live harness | None |
| C2A | Local playlist/concert drafts and bounded structural inspection | **VERIFIED** — traversal/duplicate/symlink/size tests | Synthetic fixtures | None |
| C2B | Schema-1 `legacy verify`: manifest checksums/counts, row schema, evidence links | **VERIFIED** — 11 dedicated tests; gate PASS | Qualified read-only against the authoritative archive | Retained; server apply is C5 |
| C3 | Pinned OpenAPI 1.0.1 candidate (live-qualified baseline 1.0.0); typed client; health/status/capabilities, search, browse/inspect, artwork, favorites | **VERIFIED** — C3 mock/unit tests; full gate PASS | **QUALIFIED** — 45/45 disposable live checks at the 1.0.0 baseline incl. served bytes/version/ETag; [C3-IMPLEMENTATION](evidence/C3-IMPLEMENTATION.md). 1.0.1 re-qualification pending | Re-run the live suite against the 1.0.1 candidate |
| C4 | Device automation login, magic-link native session, rotation, encrypted Linux OS store, status/refresh/logout, account security | **VERIFIED** — unit/mock tests; full gate PASS | **QUALIFIED (disposable)** — device + loopback-SMTP magic link + storage/refresh/logout; browser Auth UI/security review external; [C4-AUTH](evidence/C4-AUTH.md) | External Auth UI/S3-05 review |
| C5 | MQL, static/dynamic/concert playlists, listener facts/preferences/genres/autoplay, history/statistics, portability, shares, notifications | **VERIFIED** — 14 C5 mock tests + unit; full gate PASS | **QUALIFIED (disposable)** — all C5 checks PASS with synthetic media/state; [C5-LISTENER-STATE](evidence/C5-LISTENER-STATE.md) | Real S6-04 import remains upstream HOLD |
| C6 | All 89 admin operations: reports/CSV/snapshots, jobs/schedules/inventory/SSE, storage volumes/assets/inbound/moves/quarantine, catalog/review evidence/corrections/legacy/quality/merge/split/genres/edits/credits/merge-journal/vocabulary, artwork/owner-artworks, providers, accounts/capabilities/sessions/invitations, notifications, metrics, typed dispatch | **VERIFIED** — 22 C6 mock tests, C5 coverage tests, generated 89-row matrix; full gate PASS | **QUALIFIED (disposable)** — reports/jobs/storage/catalog/artwork/providers/accounts/inventory/metrics/notifications; [C6-ADMIN](evidence/C6-ADMIN.md), [coverage](C6-COVERAGE.md) | Real-scale/provider queues external |
| C7 | CalVer metadata, deterministic source/binary archives, checksums, five completions, install/upgrade/rollback, CI, signing preparation | **VERIFIED** — version + packaging checks in gate; packaged x86_64 binary executed | **PARTIAL** — Linux x86_64 qualified; ARM64 runtime unavailable; signing/publication not performed; [C7-RELEASE](evidence/C7-RELEASE.md) | ARM64 hardware qualification; owner-authorized release |

## Evidence

- [VERIFICATION](evidence/VERIFICATION.md) — commands, literal gate verdict, test
  counts, warnings and scope.
- [COMPLETION-AUDIT](evidence/COMPLETION-AUDIT.md) — master C0–C7 audit.
- [C3-LIVE](evidence/C3-LIVE.md) and [report](evidence/C3-LIVE-REPORT.json) — 45/45
  disposable qualification.
- [C3-IMPLEMENTATION](evidence/C3-IMPLEMENTATION.md), [C4-AUTH](evidence/C4-AUTH.md),
  [C5-LISTENER-STATE](evidence/C5-LISTENER-STATE.md), [C6-ADMIN](evidence/C6-ADMIN.md),
  [C7-RELEASE](evidence/C7-RELEASE.md).
- [C6 coverage](C6-COVERAGE.md) — all 89 administrative operations.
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
| 2026-12-02 compat/CLI | Re-pinned the CLI to the committed 160-path/184-operation `1.0.1` artifact (`bb0e2189…c09`, 443,615 bytes) and aligned the generated scope map with the API: provider circuits use `providers.read|write`, the job collection uses `operations.read`, and playlists/MQL/history/notifications/shares/user-state use `listener.read|write`; `capabilities` no longer advertises those listener routes as session-only. Added credential-store preflight before one-time device/magic-link approval and in `doctor`; the packaged Debian layer rejects interactive login with exit 3 before any network request, while native Linux `systemd-creds 256+` passes a real encrypt/decrypt preflight. Added launcher CA support (`MELODEE_CA_FILE`/`MELODEE_CA_BUNDLE`, read-only mount, one validated bundle, certificates only) and proved with a local CA-signed endpoint that the correct CA succeeds while wrong CA, wrong hostname and untrusted certificates fail with verification enabled. A real disposable API journey exercised status/doctor/capabilities/search/browse/show/playlists/state/admin jobs/providers plus 401/403/expired-denial and device-flow start. Implemented the 13 new administrative command families (account invitations, catalog artist/release/track edits and credits, editing vocabulary, merge journal, owner artworks, storage asset detail) plus non-administrative `artist show` and `auth accept-invitation`, with real API calls, confirmation gates, private one-time-token files and positive/negative mock tests. CLI gate at `ac886a26…` (174/199/89/245): `17 checks: 17 passed, 0 failed`, `RESULT: PASS`. |
| 2026-12-01 1.0.1 | Re-pinned the vendored artifact to the `1.0.1` remediation candidate (upstream commit `0267c458…`, SHA-256 `9241a9ab…`, 440,301 bytes; surface unchanged at 159/183/76/214). Updated the contract constants, generated catalog, drift checks, release metadata, live-harness pin and current docs; adopted opaque composite public-share cursors and the bounded playback window. Unit/mock tests, `check-openapi.py`, `generate-openapi-client.py --check` and `release-version.py --check` pass. Live qualification against 1.0.1 remains pending; the recorded 45/45 run used 1.0.0. |
| 2026-11-30 v1.0.0 | Verified tag `v1.0.0` (annotated `ab66dfc2…` → commit `f77dba9e…`) and artifact SHA-256 `98abbf13…`; vendored the exact tag, regenerated the 183-operation catalog, removed the 1.6.2 pin assumptions, and re-pinned compatibility to 1.0.0 with no downgrade bypass. Implemented the full C5 surface, 14 additional admin operations (76 total), account-security/automation/compatibility commands, CalVer `2026.11.0-rc.1`, deterministic packaging/CI/signing preparation, and updated docs/evidence. Full gate and **45/45** live checks passed against the exact v1.0.0 API with synthetic media/state and loopback SMTP. ARM64 runtime, browser Auth UI/security review, real-scale and publication remain external. |

No upstream, production, push, release or deploy change occurred. The agent
created no commit; changes are left for owner/repository-server review.
