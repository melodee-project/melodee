# Contract reconciliation and unresolved gaps

> **Historical measurement.** Sections 1–4 and 8 record a reconciliation run
> against OpenAPI `1.0.0`/`1.0.1`. The current pin is OpenAPI `1.7.0`, artifact
> SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`
> (799,548 bytes; 234 paths, 287 operations, 363 schemas, 126 administrative
> operations). Section 5 is updated to the implemented principal read; section 7
> is updated to the resolved reads; section 11 lists what remains. Do not read the
> historical counts below as current surface claims.

Pinned authority for the historical reconciliation: `melodee-api` commit
`f77dba9ea1b85bece26cb72b19088f3f41087371`,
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

## 2. Corrections import dry run and apply

- Operation: `adminImportCorrections` (`POST /api/v1/admin/corrections/import`).
- Historical contract: request body `CorrectionDocument`, no query parameters.
- Current contract: publishes the `dryRun` query parameter and
  `CorrectionImportReport.dryRun`; the UI validates with the dry run and binds
  apply to the exact reviewed document. Current UI state: **both enabled**.
- Historical required correction published in 1.7.0.

## 3. Artwork maintenance

- Operations: `adminPruneArtwork`, `adminPruneArtworkCache`.
- Historical contract: request body `{type: object}` with no properties.
- Current contract: publishes `keepRevisions` (0–100, default 2) and `maxBytes`
  request bodies with bounded result schemas. Current UI state: **enabled** with
  explicit confirmation and server-reported counts.

## 4. Quality reassessment scope

- Operation: `adminReassessQuality` (`POST /api/v1/admin/quality/reassess`).
- Current contract: publishes the optional `?limit=` query parameter and the
  bounded batch result. Current UI state: **enabled** as a bounded batch on the
  Track Quality page; the server reports scanned/reassessed/failed counts and no
  score is computed in the browser.

## 5. Capability discovery is the authenticated principal read

The API publishes the signed-in caller's effective authority at
`GET /api/v1/auth/principal` (`getAuthPrincipal`). The UI makes exactly one
authenticated read before any page mounts and maps the returned `capabilities`
array to `granted`/`denied` in memory:

- every known account capability is explicitly granted or denied;
- unknown capability names are ignored, never treated as a grant;
- `status != active` or a non-null `automationScopes` credential carries no
  interactive administration authority;
- no `403`-based capability probes are made, and no extra administrative reads
  are spent on discovery.

`admin_providers` now gates `/api/v1/admin/providers/*` (the historical
`admin_catalog` mismatch is resolved). The account UI grants it and the Provider
Circuits page checks it. A page's own successful read or `403` still updates the
same in-memory map. The UI never treats a hidden control as authorization.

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

## 7. Read operations and cold deep links

The 1.0.0-era read gaps are resolved in the current contract:

| Data | Current operation | UI behavior |
|---|---|---|
| Artist detail | `getArtist` | Cold deep link loads the canonical Artist, aliases, releases, locks and relationships |
| Storage asset detail | `adminGetStorageAsset` | Direct asset read; selected inventory row is only a fallback |
| Track merge journal | `adminListMerges`, `adminGetMerge` | `/corrections/merges` lists saved journals and shows reference/dropped-credit detail |
| Artwork for an owner | `adminListOwnerArtworks`, `adminGetOwnerArtwork` | Current/retired/additional revisions and derivative detail are listed |
| Account invitations | `listAdminAccountInvitations`, `createAdminAccountInvitation`, `cancelAdminAccountInvitation`, `reissueAdminAccountInvitation` | List, create, cancel and re-issue; one-time enrollment token |
| Track metadata and deletion | `adminUpdateTrack`, `deleteAdminTrack`, `adminTrackTags`, `adminWriteTrackTags` | Curation editor and capability-gated cascade delete |

Remaining rehydration limits:

| Data | Limit | Safe UI behavior |
|---|---|---|
| Job eligibility | `adminGetJob` has no `cancelEligible`/`retryEligible` | Read eligibility from the bounded inventory row; disable controls if the row is not found |
| Job event history | SSE carries the current snapshot, not history | Show only snapshots; no inferred progression |
| Virtual Releases | No virtual-release endpoint/filter to enumerate the full set | Bounded loaded-page filter with explicit coverage note |
| Review list filters | No published list filters | Current-page-only filter, explicitly labeled |
| Track list filters/sort | Only `limit` and `cursor` for the native list | Current-page filter; global search for server queries; no fake total |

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
arbitrary metadata PATCH (beyond the documented Track/Release/Artist editors),
arbitrary media playback, blind batch merge, blanket review resolution,
notification retry/arbitrary text, webhook setup, protocol enable/disable,
open account creation, or global device-approval list is offered. Review bulk
deletion closes selected cases with an audit entry or a review-linked Track
cascade; it is not a blanket "resolve all". The pinned contract does not
authorize the other actions, and the UI does not stub them as if they existed.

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

1. Document the corrections dry-run query and preview semantics.
2. Publish bounded artwork prune/cache request schemas.
3. Document quality reassessment scope/query and add a batch contract.
4. Publish success-body schemas for the remaining referenced operations that
   still have none (the historical count was 28 of 130; audit against the current
   artifact before acting).
5. Correct the 200/204 response drift on the seven mutating operations.
6. Add an Auth UI post-sign-in continuation for the administration origin/path.

Resolved in 1.7.0: Artist, asset, merge-journal and owner-artwork reads; account
invitation list/cancel/re-issue; provider-circuit `admin_providers` enforcement;
and the principal capability read. The UI no longer needs a separate
capability-discovery endpoint or 403 probes.
