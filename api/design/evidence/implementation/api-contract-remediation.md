# API contract remediation — P0 defects

Baseline: OpenAPI 1.6.0, 102 paths / 114 operations, commit `185adb6`.

## API-R01 — Schedule deletion after an occurrence

**Reproduced defect:** `job_schedule_occurrence.schedule_id` referenced
`job_schedule(id)` without cascade. Physically deleting a schedule that had
produced an occurrence raised a foreign-key error and surfaced as HTTP 500.

**Remediation:** migration `0042_schedule_retirement` adds `retired_at`/`retired_by`.
Deletion now retires the schedule atomically:

- enabled=false, revision incremented, actor recorded;
- occurrence and job history retained;
- list/update/due-scheduler queries exclude retired schedules;
- idempotent repeat delete returns 204; unknown schedule returns 404;
- concurrent due-scheduler/deletion is serialized by the existing row lock and
  the retired filter.

API regression covers due occurrence → retire → hidden from list → occurrence
history retained → idempotent delete → 404 unknown.

## API-R02 — Automation-token scope mismatch

**Defect:** OpenAPI request enum published only three scopes; runtime/documentation
accept eight.

**Remediation:** a single `AutomationScope` schema now lists all eight scopes.
Runtime `automation::SCOPES` is the authoritative registry; `device::SCOPES` is a
const alias, not a second copy. Contract test compares the published enum with
runtime exactly. API test rejects `root` with 422 and issues a token containing all
eight scopes. Capability intersection is unchanged.

## API-R03 — Report filter/timezone contract

**Defect:** ingestion report range/timezone parameters were absent from OpenAPI.

**Remediation:** `fromMillis`, `toMillis` and `timezone` are documented with
defaults/bounds. Semantics: inclusive instants mapped to local calendar days via
the IANA timezone (default UTC); default range 30 days; maximum 366 days.
Invalid timezone remains 422; reversed/overlong ranges are 400. JSON and CSV use
the same filtered range. API tests cover UTC, America/New_York, invalid timezone,
reversed and overlong ranges, and CSV output.

## API-R04 — Artwork upload contract

**Defect:** raw image upload was published as a generic JSON object.

**Remediation:** operation documents raw `image/jpeg`/`image/png` bodies,
1 byte–10 MiB, decoded dimensions ≤12,000 and ≤80,000,000 pixels, 201
`ArtworkResponse`, 400/413/503 errors and the immutable JPEG variant response.
API tests cover unsupported/malformed uploads leaving zero artwork rows, plus the
existing successful upload/replacement/variant/ETag path.

## Contract status

- Previous: 1.6.0 / `8b1bf3f6…`
- Remediated: 1.6.2 / digest printed in `openapi/v1/PROVENANCE.json`
- URL major remains 1; changes are additive/corrective.

OpenAPI 1.6.1 also reconciles the automation/device scope enum. Remaining P0
contract work (full administrative inventory, 64-vs-60 reconciliation, operation
IDs/error/content audit) is tracked separately.
