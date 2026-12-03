# Upstream contract defect re-verification

> **Historical record.** The verification below was performed at the
> never-published `1.0.0` baseline. The current CLI pin is the `1.1.0`
> remediation candidate; it changes only public-share pagination/playback-window
> behavior, so these defect findings and authorization boundaries still apply.
> See [contract provenance](../../contracts/openapi/README.md).

## Status at the 1.0.0 baseline

**Pinned authoritative baseline:** `melodee-api` tag `v1.0.0`, commit
`f77dba9ea1b85bece26cb72b19088f3f41087371`, OpenAPI `1.0.0`, artifact SHA-256
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`.

All four P0 defects documented below were remediated in the development-era
1.6.2 revision and remain fixed in the 1.0.0 baseline; they were re-verified
through the CLI and disposable API. The current audit is
[CONTRACT-AUDIT-1.0.0](CONTRACT-AUDIT-1.0.0.md), with the earlier
[1.6.2 audit](CONTRACT-AUDIT-1.6.2.md) retained as history. The remaining
error-schema gap and undocumented artwork cache metadata are contract
documentation/interoperability items, not CLI bypasses. The sections below are
the **historical 1.6.0 verification record** and are retained unchanged.

## Historical status (OpenAPI 1.6.0)

**Pinned revision at that time:** `melodee-api` commit
`185adb6795337a5f0c1ac46398d6fa66a1504325`, OpenAPI `1.6.0`, artifact SHA-256
`8b1bf3f6cfbd753098e25e9e3e83fb8169c0b240c36c3a02fd0bd6917a8331f9`.

**Historical result:** all four previously reported contract defects remained in
the committed 1.6.0 artifact. The CLI and harness adapted to the actual
implementation and recorded the mismatches rather than hiding them.

At that verification time the sibling `melodee-api` working tree also contained
uncommitted remediation work (working artifact `1.6.2`). That work was not
committed or published and was not used. It was subsequently committed as
`480eb9e`; this document now records both the historical failure and the current
remediation.

## 1. Schedule deletion after an occurrence — 1.6.0: not remediated

Committed source still has a non-cascading foreign key and an unguarded delete:

```text
$ git show HEAD:migrations/0012_operations.sql | sed -n '96,100p'
CREATE TABLE job_schedule_occurrence (
    schedule_id BIGINT NOT NULL REFERENCES job_schedule (id),
    ...
$ git show HEAD:src/store/operations.rs | grep -n "DELETE FROM job_schedule" -A2
568:    let removed = sqlx::query("DELETE FROM job_schedule WHERE public_id = $1")
```

Live CLI observation (report `C6-LIVE-REPORT.json` →
`c6.schedule_delete_after_occurrence`):

```json
{"code":"SERVER_ERROR","http_status":500,"server_code":"internal"}
```

A future schedule deletes successfully before an occurrence; the same delete
after `run-due` returns HTTP 500. The CLI reports the server error with exit 6
and preserves the server code/status.

## 2. Automation-token scope enum — 1.6.0: not remediated

Committed `AutomationTokenRequest.scopes.items`:

```json
{"type":"string","enum":["catalog.read","catalog.favorite.write","playback.report"]}
```

The handler accepts the eight granular scopes. The live harness issued an
8-scope admin token through `POST /api/v1/auth/automation-tokens` and used it for
every C6 call, proving the published enum is stale. No scope was bypassed: the
server still enforced scope∩capability.

## 3. Report range/timezone parameters — 1.6.0: not remediated

Committed `GET /api/v1/admin/reports/ingestion` parameters:

```json
["format"]
```

The handler accepts `fromMillis`, `toMillis` and `timezone`. The live harness
called all three through the CLI and received a report labelled `timezone: UTC`;
the CLI keeps sending them because they are implemented behavior, while the
contract drift is documented.

## 4. Artwork upload request body — 1.6.0: not remediated

Committed request-body media types for
`POST /api/v1/admin/artworks/{owner_kind}/{owner_id}`:

```json
["application/json"]
```

with a generic object schema, while the handler consumes raw JPEG/PNG bytes. The
live harness uploaded a PNG as raw bytes with `Content-Type: image/png` and the
API stored it successfully. The CLI sends the actual implementation contract and
records the published mismatch.

## 5. Refresh/rotation endpoint — still absent

No operation id or path contains `refresh` or `rotation` in 1.6.0. The CLI
deliberately implements no refresh flow; `auth login` obtains one expiring
scoped credential. Browser Auth UI, device matrix and independent S3-05 review
remain external.

## Reproduce

```bash
cd ../melodee-api
git rev-parse HEAD
git show HEAD:openapi/v1/openapi.json | sha256sum
git show HEAD:openapi/v1/openapi.json | python3 -c '
import json,sys
d=json.load(sys.stdin)
print(d["info"]["version"])
print(d["components"]["schemas"]["AutomationTokenRequest"]["properties"]["scopes"]["items"])
print([p["name"] for p in d["paths"]["/api/v1/admin/reports/ingestion"]["get"]["parameters"]])
print(list(d["paths"]["/api/v1/admin/artworks/{owner_kind}/{owner_id}"]["post"]["requestBody"]["content"]))
'
cd ../melodee-cli
python3 scripts/c3/live.py
python3 -c 'import json; d=json.load(open("design/evidence/C3-LIVE-REPORT.json")); print(d["c6"]["upstream_defects"])'
```
