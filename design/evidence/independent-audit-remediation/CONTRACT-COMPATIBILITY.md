> **Historical evidence.** This record describes the 1.1.0 independent-audit
> remediation candidate at the time it was written. It is preserved as evidence
> and is not a current-contract statement. For current values use
> `api/openapi/v1/PROVENANCE.json` and the artifact itself; the current
> compatibility decision table is `api/docs/contract-compatibility.md`.

# API contract compatibility

## Version

The authoritative contract is `api/openapi/v1/openapi.json`, now **1.1.0**
(SHA-256 `f31cca80be3f71950c34aebee84e56a4e1c41da9fdbc6e78b87e300af58ba28d`,
512,724 bytes, 176 paths / 201 operations / 247 schemas / 90 administrative
operations). The URL major remains `/api/v1`.

`1.1.0` is a MINOR correction of the unpublished 1.0.0/1.0.1 candidate. It is not
published, tagged or production-qualified. The reason for a bump is recorded in
`api/CHANGELOG.md` and `api/docs/api-versioning.md`.

## Restored request compatibility

- `POST /api/v1/auth/device/approve`: `clientId` and `scopes` are optional again.
  When supplied they must exactly match the stored grant; omission uses the
  stored, already-reviewed grant and never widens it. A legacy `{userCode}` body
  returns 200.
- `POST /api/v1/admin/artworks/prune`: body optional, default retention 2.
- `POST /api/v1/admin/artworks/prune-cache`: body optional; omission preserves
  the current cache rather than deleting it.
- `GET /api/v1/tracks`: a legacy bare-UUID cursor is accepted and upgraded to the
  current keyset tuple; malformed/ambiguous cursors still fail.
- `POST /api/v1/admin/quality/reassess` was already query-only; the contract still
  documents its optional limit.

## Additive surface

- `GET /api/v1/search` documents `q`, `type`, `cursor` and integer `limit`.
  `nextCursors` remains in responses but is no longer required in the schema.
- `GET /api/v1/auth/sessions` now documents a `SessionDto[]` response with
  `state` (`active` / `awaiting_refresh`) and `current`.
- `TrackDetail` additive fields (`credits`, `memberships`, `membershipTotal`,
  `membershipsTruncated`, `revision`) are no longer required for strict legacy
  decoders.
- `AutomationScope` retains the 12-value remediation vocabulary. Exhaustive
  clients must treat unknown scope values as unsupported; this is the one
  additive-but-breaking schema expansion retained, and it is why the API bumped
  MINOR rather than PATCH.

## Consumer synchronization

- `python3 scripts/contracts.py sync` re-vendored the artifact to Admin UI, Auth
  UI and CLI; `scripts/contracts.py check` passes byte-for-byte.
- Admin UI/Auth UI `schema.d.ts`, generated validators and release metadata were
  regenerated; both contract checks pass (`1.1.0`, digest prefix `f31cca80be3f…`,
  247 schemas).
- CLI `src/generated/operations.rs` was regenerated (`search` query params
  `q,type,cursor,limit`), and `src/contract.rs` pins the new version/digest.
- CLI `server status`, mock transport, contract and fixture tests pass.

## Committed-artifact diff (1.0.1 → 1.1.0)

`cli/scripts/openapi-diff.py` against the old committed artifact and the current
artifact reports: 176 paths, 201 operations, 0 paths/operations added or removed;
5 changed operations; 246→247 schemas; 1 added (`SessionDto`); 3 changed
(`Search`, `TrackDetail`, `SessionDto` addition); no security-scheme change.
Changed operations are `GET /auth/sessions` (response documented), `GET /search`
(optional type/cursor, integer limit), `POST /admin/artworks/prune` and
`prune-cache` (optional body), and `POST /auth/device/approve` (legacy optional
fields). The one additive-but-breaking schema change is the documented
`AutomationScope` expansion, which is why the contract is MINOR. Artifact:
`r3-composed/openapi-diff-1.0.1-to-1.1.0.md`.

## Baseline fixture and drift checks

- `api_v1::legacy_10x_requests_remain_wire_compatible` exercises the legacy
  device body, legacy Track UUID cursor and body-less prune.
- `api_v1::published_contract_documents_search_and_session_shapes` asserts the
  documented search parameters, session response schema and optional request
  bodies.
- `contract_api::administrative_inventory_is_complete_and_scope_classified`
  derives all administrative operations from OpenAPI, compares them to the
  generated inventory, and fails on runtime/inventory drift.
- `security::every_published_admin_operation_is_behaviorally_authorized` adds the
  unclassified-route negative control.
