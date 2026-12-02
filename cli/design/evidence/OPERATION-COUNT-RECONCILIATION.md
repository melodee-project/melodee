# Administrative operation count reconciliation — native API 1.0.0

**Status:** resolved against the pinned OpenAPI `1.0.0` artifact. This is a
classification reconciliation, not a change to the API or a new command count.

## Authoritative counts

Computed directly from the committed artifact (not from prose):

| Definition | 1.6.2 (`480eb9e`) | 1.0.0 (`f77dba9`, tag `v1.0.0`) |
|---|---:|---:|
| Paths | 102 | 159 |
| Operations (all methods) | 114 | 183 |
| `tags` contains `admin` | 62 | **76** |
| Path under `/api/v1/admin/` | 62 | **76** |
| Schemas | 92 | 214 |

The 14 additive administrative operations in 1.0.0 are:

| Method | Path | Operation id |
|---|---|---|
| GET | `/api/v1/admin/accounts` | `listAdminAccounts` |
| GET | `/api/v1/admin/accounts/{account_id}` | `getAdminAccount` |
| PUT | `/api/v1/admin/accounts/{account_id}/status` | `setAdminAccountStatus` |
| PUT | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | `grantAdminAccountCapability` |
| DELETE | `/api/v1/admin/accounts/{account_id}/capabilities/{capability}` | `revokeAdminAccountCapability` |
| DELETE | `/api/v1/admin/accounts/{account_id}/sessions` | `revokeAdminAccountSessions` |
| GET | `/api/v1/admin/jobs` | `adminListJobs` |
| GET | `/api/v1/admin/storage/assets` | `adminListStorageAssets` |
| GET | `/api/v1/admin/storage/inbound` | `adminBrowseInbound` |
| GET | `/api/v1/admin/reviews/{review_id}` | `adminGetReview` |
| GET | `/api/v1/admin/notifications` | `adminListNotifications` |
| POST | `/api/v1/admin/notifications/test` | `adminTestNotification` |
| GET | `/api/v1/admin/metrics` | `getMetrics` |
| PUT | `/api/v1/admin/tracks/{track_id}/genres` | `setTrackGenres` |

`enqueueIngest` and `enqueueNormalize` carry the `admin` tag despite not starting
with `admin`, so tag/path counting is authoritative. The same definition is used
by `melodee admin coverage`, the gate and the live harness.

## Authorization exception

`adminListJobs`, `adminListNotifications` and `adminTestNotification` carry the
`admin` tag but the 1.0.0 transport permits only an interactive session for them
(the job-inventory route is outside the scoped job control/schedule/event prefix). They remain part of the 76 and are implemented; an automation credential
receives `INTERACTIVE_SESSION_REQUIRED`. This is an upstream authorization
boundary, not a missing operation.

The five auth-tagged lifecycle operations (`login/logout/device/refresh/self
revoke`, automation/credential management) are not counted as administrative even
when they manage credentials. They belong to the C4/account-security surface.

## Reproduce

```bash
python3 - <<'PY'
import json, subprocess
for ref in ("480eb9e", "v1.0.0^{}"):
    raw = subprocess.check_output(
        ["git", "-C", "../melodee-api", "show", f"{ref}:openapi/v1/openapi.json"])
    doc = json.loads(raw)
    ops = [(m, p, o) for p, item in doc["paths"].items()
           for m, o in item.items() if m in {"get","post","put","patch","delete"}]
    print(ref, doc["info"]["version"], len(doc["paths"]), len(ops),
          sum("admin" in o.get("tags", []) for _, _, o in ops),
          sum(p.startswith("/api/v1/admin/") for _, p, _ in ops),
          len(doc["components"]["schemas"]))
PY
melodee -o json admin coverage | \
  python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["contract"], d["operation_count"], d["admin_operation_count"])'
```

Expected: `1.0.0 159 183 76 76 214` and `1.0.0 183 76`.
