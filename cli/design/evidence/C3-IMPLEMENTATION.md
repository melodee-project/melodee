# C3 — secured native client implementation evidence

**Status:** VERIFIED for implementation and automated verification; qualified
against a disposable real API. C4 device authentication and OS credential storage
are recorded separately in [C4-AUTH](C4-AUTH.md).

## Pinned contract

| Item | Value |
|---|---|
| Upstream tag / commit | `v1.0.0` / `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| OpenAPI | 3.1.0, contract `1.0.0`, URL major `1` |
| Artifact | `contracts/openapi/v1/openapi.json` |
| SHA-256 | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| Surface | 159 paths / 183 operations / 76 administrative / 214 schemas |
| Gate check | `python3 scripts/check-openapi.py` |
| Live check | served bytes equal the vendored artifact, version/ETag headers checked |

## Baseline

Before C3 implementation the complete gate passed (13 checks, 0 failures; 65
tests at that point) and the C2B/legacy work was untouched. The pinned artifact
and test-credential documentation were then reconciled before code was added.

## Implemented surface

- `server health`, `server status`, `server capabilities`, extended `doctor`.
- `search QUERY`, `artist list`, `release list|show`, `track list|show`,
  `favorite list|show|add|remove`.
- Handwritten typed DTOs/transport (ADR-0029), same-major version negotiation,
  additive-field tolerance, bounded paging, structured server errors preserving
  code/status/`X-Request-Id`.
- Bearer token from `MELODEE_AUTOMATION_TOKEN` or private `--token-file`; rejected
  for non-loopback HTTP and never accepted as a CLI value, TOML field, URL or
  output. No redirects, no TLS bypass, existing timeout/body limits retained.
- JSON is the primary contract output; table and CSV are human/diagnostic
  projections for list/search reports.

## Tests

- 34 binary unit tests passed (plus one ignored OS-store test) at the final candidate, covering the C3 contract/client,
  C4 device/credential-store and C6 generated-operation/transport paths (artifact/version, DTO tolerance,
  limits, token handling, errors, UUID validation, URL/query encoding, output
  escaping).
- 15 fast C3 mock-transport tests (`tests/c3_mock.rs`), plus 17 C6 admin/reporting
  mock tests (`tests/c6_mock.rs`): paths/query encoding,
  pagination, detail shapes, favorite mutations, 403 correlation, wrong major,
  malformed JSON, missing/invalid token, non-loopback HTTP, unavailable server,
  table/CSV.
- Live harness `python3 scripts/c3/live.py`: **30 checks PASS** against a clean
  real API build (22 C3/C1/system + 3 C4 + 6 C6); report at
  [C3-LIVE-REPORT.json](C3-LIVE-REPORT.json). It also ran four upstream
  server-side S1-06 tests (concurrent ingest, capture effect, crash recovery,
  reporting rollups), all passing.
- Full ordinary gate (`python3 scripts/do-prechecks.py`) is recorded in
  [VERIFICATION](VERIFICATION.md).

## Contract refresh to 1.0.0

The official `v1.0.0` baseline replaces the development-era `1.6.2` pin. It is a
strict superset of the previous 114 operations: 0 removed, 69 added, 9 existing
auth/response shapes changed, and no called operation id changed. The generated
183-operation catalog includes all 76 administrative operations and the S4
listener-state surface. The transition is a single reviewed re-pin by tag, commit
and digest; the client does not select the numerically highest version and has no
open-ended downgrade bypass. See [CONTRACT-AUDIT-1.0.0](CONTRACT-AUDIT-1.0.0.md)
and the [1.6.2→1.0.0 comparison](OPENAPI-1.6.2-TO-1.0.0.md).

## Limits

- The disposable C3 test credential keeps its three-scope vocabulary; C4 device
  login can request all eight published `AutomationScope` values, and account
  capabilities are still required by the server.
- Audio streaming/download through the authenticated CLI is outside C3; the CLI
  reports play events but does not implement a player. C5/C6 are separate packet
  evidence.
- The disposable test credential cannot self-revoke through the API; revocation
  behavior is exercised by a fixture-level database update. C4's device-issued
  automation credential uses the published self-revoke endpoint.
