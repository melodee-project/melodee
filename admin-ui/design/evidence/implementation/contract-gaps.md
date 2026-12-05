# Contract reconciliation and unresolved gaps

Pinned authority: `melodee-api` commit `f77dba9ea1b85bece26cb72b19088f3f41087371`,
OpenAPI `1.0.0`, artifact SHA-256
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`.
The design kit's recorded discrepancy is resolved: the same artifact (git blob
`83f7ea2bbf113a10ab1d6c9bba334416aaed7017`) is the current committed release
baseline. The sibling API worktree contained uncommitted owner changes (including
a 1.0.1 crate version) when inspected; they were neither modified nor consumed as
authority. The disposable integration build was created from committed
`f77dba9` with `git archive`. `1.6.2`/`1.8.0` were internal development-era revisions, never
supported public versions; the reset changed release metadata only. See
`contracts/openapi/PROVENANCE.json` and the upstream `CHANGELOG.md`.

Every action below is either implemented against verified OpenAPI semantics,
implemented against a committed server response type and verified by
disposable-stack integration, or held in a safe disabled state with the exact
reason. No endpoint, field or permission was invented.

## 1. Undocumented success bodies

53 of 183 operations publish no 2xx response content. 28 of the 130 operations
referenced by the screen inventory are affected. Most are documented as 204
(no body); several publish `200` while the committed handler returns `204`.
The transport accepts `200/201/202/204` for no-body mutations so it does not
invent a body where the server sends none.

Supplemental response schemas derive from the committed Rust types and are
registered in `contracts/supplemental-responses.json` with evidence paths:

| Operation | Committed response type | UI use |
|---|---|---|
| `listSessions` | `sessions.rs` `SessionDto` (camelCase) | Devices & Sessions |
| `adminQualityCalibration` | `calibration.rs` `CalibrationReport` | Track quality, quality report |
| `adminRunDueJobSchedules` | `operations.rs` `RunDueDto {enqueued}` | Schedules |
| `adminPruneArtwork` | `artworks.rs` `PruneDto` | Gated; shape only |
| `adminPruneArtworkCache` | `artworks.rs` `CacheBudgetDto` | Gated; shape only |

The drift gate asserts the five supplemental schemas and the generated runtime
validators. The real-stack integration must compare these against the served
API; a mismatch is a contract failure, not a display bug.

Response-code drift observed in the committed handlers (documented `200`,
actual `204`): `adminResolveReview`, `adminCreateArtistAlias`,
`adminSetTrackLock`, `adminSetArtistLock`, `adminSetReleaseLock`,
`adminLockTrackAsset`, `adminSplitMerge`. The UI treats these as no-body
mutations and re-reads state.

## 2. Corrections import is dry-run only (gated apply)

- Operation: `adminImportCorrections` (`POST /api/v1/admin/corrections/import`).
- Pinned contract: request body `CorrectionDocument`, no query parameters, no
  documented preview semantics.
- Committed implementation: accepts `?dryRun=true|false` (`corrections.rs`
  `ImportQuery`), and returns `CorrectionImportReport.dryRun`.
- UI state: **validation dry run enabled**, **apply disabled** with an explicit
  notice. The dry run sends only the exact query parameter observed in the
  committed source; no client-side fake dry run is performed.
- Required correction: publish the query parameter, bounds and apply semantics
  in the OpenAPI artifact, then enable apply.

## 3. Artwork maintenance is gated

- Operations: `adminPruneArtwork`, `adminPruneArtworkCache`.
- Pinned contract: request body `{type: object}` with no properties, and no
  documented success content.
- Committed implementation: `keepRevisions` (default 2) and `maxBytes`.
- UI state: **actions disabled** with the exact operation/field evidence. The
  page displays the candidate controls but never sends a guessed destructive
  maintenance request. Upload/fetch remain available on the owner artwork page.
- Required correction: publish bounded request schemas, retention semantics and
  success bodies.

## 4. Quality reassessment scope is under-specified

- Operation: `adminReassessQuality` (`POST /api/v1/admin/quality/reassess`).
- Pinned contract: opaque `{type: object}` request body, no query parameters.
- Committed implementation: optional `?limit=` and a **global bounded batch** of
  stale assessments, not a per-Track reassessment.
- UI state: **per-Track and batch reassessment are not exposed**; the Track
  quality page carries an explicit disabled-state explanation. Read-only
  assessment and calibration remain available.
- Required correction: document the query parameter, scope, bounds and result
  semantics; then add a batch control separate from the Track page.

## 5. Capability discovery has no endpoint

The API publishes no operation returning the signed-in account's capabilities.
The UI discovers five capabilities with bounded, safe reads and treats the
server's 200/403 result as authoritative:

| Capability | Probe |
|---|---|
| `admin_jobs` | `GET /admin/job-controls` |
| `admin_catalog` | `GET /admin/reviews?limit=1` |
| `admin_storage` | `GET /admin/storage/volumes` |
| `admin_reports` | `GET /admin/reports/snapshots` |
| `admin_accounts` | `GET /admin/accounts?limit=1` |

`admin_providers` has **no enforcing operation** in 1.0.0. Provider circuit
routes require `admin_catalog`. The account UI can grant `admin_providers`, and
the page documents that it currently grants no route access. The probes run only
for an authenticated session, live in memory, and are never cached to storage.
A page's own 200/403 also updates the map. The UI never treats a hidden control
as authorization.

## 6. Cross-application post-sign-in continuation is not supported

The Auth UI's `src/api/continuation.ts` allowlists only its own `/auth/account/*`
and `/auth/device` routes. It does not accept an administration path as a
post-sign-in continuation. The admin UI therefore:

- links to the configured same-origin Auth UI login/device/bootstrap entry;
- shows a safe internal continuation link on `/auth/required`;
- never passes a token, code, account identifier or external URL.

A seamless return requires an Auth UI change (or an owner-approved proxy landing
page). This is an external integration blocker, not a reason to build a second
sign-in form.

## 7. Missing read operations and cold deep links

| Data | Gap | Safe UI behavior |
|---|---|---|
| Artist detail | No Artist GET; no relationship-count endpoint | Rehydrate from the selected list/search object; cold deep link shows the id, not an invented name/count |
| Storage asset detail | No asset GET and no asset-id filter | Rehydrate from selected inventory row or first bounded inventory page; otherwise explicit unavailable state |
| Merge journal | No GET/list operation | Split requires a known journal id; contents are not previewed and reversal is not claimed |
| Artwork for an owner | No owner-artwork lookup/list | Show only upload/fetch responses in this session; no fabricated existing artwork |
| Job eligibility | `adminGetJob` has no `cancelEligible`/`retryEligible` | Read eligibility from the bounded inventory row; disable controls if the row is not found |
| Job event history | SSE carries the current snapshot, not history | Show only snapshots; no inferred progression |
| Virtual Releases | No virtual-release endpoint/filter | Bounded loaded-page filter with explicit coverage note |
| Artist aliases | Create only; no list/delete | Create form only; no fabricated alias list |
| Review list filters | No published list filters | Current-page-only filter, explicitly labeled |
| Track list filters/sort | Only `limit` and `cursor` | Current-page filter; global search for server queries; no fake total |

## 8. Field and query vocabulary verified from the implementation

- Track lock fields: `title`, `track_artist_credits`.
- Release lock fields: `title`, `original_year`, `main_artist`,
  `classification`.
- Artist lock fields: `display_name`, `kind`.
- Job kinds: `ingest`, `probe`, `normalize`, `reconcile`, `publish`,
  `import_state`, `reassess`, `cleanup`, `report`.
- Job states: `queued`, `running`, `succeeded`, `failed`, `cancelled`.
- Release classification: `studio`, `live`, `compilation`, `soundtrack`,
  `original_cast`, `classical`, `spoken_word`, `other`.
- Overlap policy: `coalesce`, `skip`, `queue`.
- Volume status: `active`, `locked`, `missing`.
- Asset availability filter: `available`, `quarantined`, `unavailable`.
- Location integrity filter: `staged`, `published`, `verified`, `failed`,
  `moving`, `retired`, `reclaimed`.
- Notification delivery states: `queued`, `sending`, `sent`, `failed`,
  `suppressed`.
- Review states: `open`, `resolved`, `rejected`.
- Account: `active`, `disabled`.
- Six capabilities and eight automation scopes from the committed registries.

Unknown server values render neutrally with the actual string and an explanatory
tooltip; they are never mapped to a guessed success/danger state.

## 9. Deliberately absent controls

No server restart/update, log tail, audit feed, backup/restore, volume
create/delete, mount-path change, direct file delete, worker progress update,
arbitrary metadata PATCH, Track delete, arbitrary media playback, bulk merge,
bulk review resolution, notification retry/arbitrary text, webhook setup,
protocol enable/disable, account invite/create, or global device-approval list is
offered. The pinned contract does not authorize these actions. The UI does not
stub them as if they existed.

## 10. Security and display decisions

- The browser session is an API-owned HttpOnly cookie; CSRF is sent from the
  `melodee_csrf` cookie on unsafe methods. No bearer token is stored.
- The `StorageVolume.mountPath` field is returned by the API but is deliberately
  not displayed, copied or placed in a URL or diagnostic.
- Safe relative asset paths and legacy source paths are displayed as returned;
  no private absolute path is constructed.
- One-time automation and compatibility secrets live only in component memory.
  Issued token state is removed from history state immediately; a refresh cannot
  restore it.
- Server error messages are not echoed verbatim; stable codes and sanitized
  request ids are shown.

## 11. Required upstream work

1. Publish success-body schemas for the 28 referenced operations (or explicitly
   mark no-content).
2. Document the corrections dry-run query and preview semantics.
3. Publish bounded artwork prune/cache request schemas.
4. Document quality reassessment scope/query and add a batch contract.
5. Add read operations for Artist, asset, merge journal and owner artwork, or
   approve the documented rehydration limits.
6. Align provider-circuit capability enforcement (`admin_catalog` vs registry
   `admin_providers`).
7. Add an Auth UI post-sign-in continuation for the administration origin/path.
8. Provide an account-capability discovery endpoint (or publish a self-account
   read) so the UI need not probe.
9. Correct the 200/204 drift on the seven mutating operations.
