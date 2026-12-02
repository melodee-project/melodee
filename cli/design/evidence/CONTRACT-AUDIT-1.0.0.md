# Contract audit — native API 1.0.0

Independent verification of the authoritative upstream artifact before the CLI
re-pin. The development-era `1.6.2` pin is preserved as history; it was never a
supported public API version.

| Item | Value |
|---|---|
| Repository | `melodee-project/melodee-api` |
| Release tag | `v1.0.0` (annotated tag object `ab66dfc2bdca2853353b6f503bdf4b35292b71a7`) |
| Commit | `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| Source development revision | `99148fd3fb5b76ea63e3c65ad60fe618e7037148` |
| Artifact | `openapi/v1/openapi.json` |
| OpenAPI | 3.1.0 |
| Contract version | `1.0.0` |
| URL major | `1` |
| SHA-256 | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| Bytes | 438,851 |
| Paths / operations | 159 / 183 |
| Administrative operations | 76 |
| Schemas | 214 |
| Unique operation ids | yes |
| Automation scopes | 8 (unchanged vocabulary) |

## Verification commands

```bash
git -C ../melodee-api rev-parse v1.0.0^{}       # f77dba9e…
git -C ../melodee-api tag -n1 v1.0.0            # release-baseline message
git -C ../melodee-api show v1.0.0^{}:openapi/v1/openapi.json | sha256sum
# 98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34
python3 scripts/check-openapi.py                # exact surface + digest
```

The artifact was copied from the committed tag, never from the upstream working
tree. The live harness re-verifies that `GET /api/v1/openapi.json` serves these
exact bytes with `X-Melodee-API-Version: 1.0.0` and `ETag: "openapi-1.0.0"`.

## Transition from 1.6.2

The deterministic comparison is
[OPENAPI-1.6.2-TO-1.0.0](OPENAPI-1.6.2-TO-1.0.0.md) /
[machine-readable](OPENAPI-1.6.2-TO-1.0.0.json).

| Measure | 1.6.2 | 1.0.0 |
|---|---:|---:|
| Paths | 102 | 159 |
| Operations | 114 | 183 |
| Admin operations | 62 | 76 |
| Schemas | 92 | 214 |
| Removed paths/operations | — | 0 / 0 |
| Added operations | — | 69 |

The CLI's previous 114 operations are a strict subset of 1.0.0; no called
operation was removed and no operation id changed. Nine existing auth/response
shapes changed, none of which the CLI consumes as a public contract change for its
supported commands. The 69 additions are the S4 listener-state/MQL/playlist/
portability/history/share/notification surface, account lifecycle/capabilities/
sessions, resource inventories, metrics and credential management.

The re-pin is explicit by version and digest. `ensure_compatible` accepts the same
URL major at or above the pinned baseline; it does not choose the highest visible
version and has no arbitrary lower-version bypass. The client does not treat the
numerically higher development-era `1.8.0` as newer than the official baseline.

## Called-operation audit

Every CLI API call is present in the pinned artifact with a concrete response
schema; the generated catalog records method, path, path/query parameters,
request/response media types, success status and automation scope for all 183
operations. The 76 administrative operations are individually mapped in
`melodee admin coverage` and exercised in the disposable live suite where
independently executable.

Documented 1.0.0 authorization exceptions, surfaced truthfully rather than
bypassed:

- `adminListJobs`, `adminListNotifications` and `adminTestNotification` carry
  administrative authority but the transport permits only an interactive
  session (`adminListJobs` is the one job route outside the scoped job control/
  schedule/event prefix).
- MQL, playlists, listener preferences/ratings/dislikes, user state, history,
  statistics, shares, notifications, account security, automation-token and
  compatibility-credential management require an interactive session.

The CLI implements those commands and uses the separately published native
magic-link session; automation credentials receive `INTERACTIVE_SESSION_REQUIRED`.
