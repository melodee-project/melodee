# PROD-01..07 administration capabilities — implementation evidence

Status: implementation and automated verification complete for the scoped API and
Admin UI journeys below. This is **not** publication, production qualification or
independent security review.

## PROD-01 — supported account provisioning

- Migration `0070_account_invitation.sql` adds `account_invitation` and
  `account_invitation_capability`. The account and its initial capability grants
  are created in the same transaction as the invitation; only the SHA-256 digest
  of the one-time token is stored.
- API: `POST/GET /api/v1/admin/accounts/invitations`,
  `DELETE /api/v1/admin/accounts/invitations/{invitation_id}` (admin_accounts,
  recent interactive authentication) and public
  `POST /api/v1/auth/invitations/accept`. Acceptance consumes the token once and
  issues one ordinary interactive session; unknown, expired, consumed and
  cancelled tokens are indistinguishable.
- Admin UI: `access/accounts/invite` (`AccountInvitePage`) creates the account
  with an explicit initial capability set, shows the one-time token exactly once,
  and lists/cancels invitations. Capability navigation/actions use the effective
  principal capabilities.
- Duplicate active display names conflict; cancellation disables the
  never-onboarded account; replaying a consumed token is rejected.

## PROD-02 — canonical metadata correction

- Migration `0071_canonical_edit_revision.sql` adds a monotonic revision to
  `artist` and `track` (`release` already had one).
- `src/store/editing.rs` implements conditional Artist, Release, Track and Track
  credit-set edits: one transaction applies the change, increments the revision
  and appends an operations-audit row. Stale revisions return
  `409 revision_conflict`; a different locked value returns `409 lock_conflict`.
  A reserved system Artist cannot be renamed. A no-op credit set does not bump
  the revision.
- Editing does not recreate canonical identities, so favorites, ratings,
  memberships, assets and listener history remain attached. Search and
  compatibility reads use the persisted normalized keys, so corrections
  propagate.
- Admin UI: Artist, Release and Track edit forms display the current revision and
  surface conflicts with a re-read action; `CreditsEditor` replaces the complete
  structured credit set under revision.

## PROD-03 — cold Artist and Track detail

- `GET /api/v1/artists/{artist_id}` returns identity, kind, sort name, revision,
  bounded aliases, a bounded Release page with a public-id cursor, and
  participation counts.
- `GET /api/v1/tracks/{track_id}` now returns `revision`, bounded `credits`
  (role/position/billing), bounded `memberships` with Release context,
  `membershipTotal` and `membershipsTruncated`.
- Admin `ArtistDetailPage` loads from the API on a cold link/reload (no
  `location.state` dependency) and lists Releases. `TrackDetailPage` shows
  credits and Release memberships.

## PROD-04 — full-catalog Track filters and sorting

- `GET /api/v1/tracks` accepts `q`, `artist`, `release`, `genre`, `year`, `sort`
  (`title|artist|release|year`) and `direction` (`asc|desc`). The store applies
  them to the whole catalog with a stable sort expression and the internal Track
  key as tie-breaker.
- The cursor is opaque (base64url JSON) and records the sort, direction, filter
  fingerprint and last sort key/public id. A cursor with different filters, a
  malformed cursor or an unavailable cursor Track is `400 invalid_cursor`.
- Admin `TracksPage` sends the filters server-side and resets the cursor on a
  filter change; the previous page-only local filter is removed.

## PROD-05 — native search continuation

- `GET /api/v1/search` ranks exact, prefix then (for short queries) substring
  matches deterministically and returns `nextCursors.{artists,releases,tracks}`.
  A continuation request supplies `type` and `cursor`; a cursor is bound to its
  query and type. Malformed or mismatched cursors are `400 invalid_cursor`.
- Admin `SearchPage` exposes per-type "Load more" controls that append the
  server-returned page and stop when the server omits the cursor.

## PROD-06 — asset, merge journal and owner artwork

- `GET /api/v1/admin/storage/assets/{asset_id}` returns the same bounded
  projection as the inventory (volume-relative path only; unknown ids are 404).
- `GET /api/v1/admin/merges` and `/api/v1/admin/merges/{merge_id}` expose a
  bounded journal from the new read-only `store/merge_history.rs` module with
  moved-reference counts, dropped credits/locks and an explicit `reversible` flag
  plus `reversalWindowDays`. Merge writes remain in `store/correction.rs`.
- `GET /api/v1/admin/artworks` and `/api/v1/admin/artworks/{artwork_id}` expose a
  bounded, owner-scoped inventory and detail distinguishing the authoritative
  original from derivative recipes; no absolute filesystem path is returned.
- Admin `AssetDetailPage` reads the single asset directly; `ArtworkPage` adds the
  owner inventory/detail; `corrections/merges` adds the journal browser.

## PROD-07 — accurate contract and restored Admin actions

- The authoritative OpenAPI documents `ArtworkPruneRequest`/`Result`,
  `ArtworkCachePruneRequest`/`Result`, the `limit` query for quality reassessment
  and the `dryRun` query for correction import, plus every new operation and its
  success schema.
- Vendored copies were re-synced, generated TypeScript and CLI bindings
  regenerated, the administrative inventory regenerated, and the Admin UI
  contract evidence (validators, matrix) regenerated.
- Admin actions restored: artwork derivative prune, artwork cache prune, quality
  batch reassessment and correction import apply (apply requires a successful dry
  run and a confirmation). Each shows real validation, conflict, forbidden and
  failure responses.

## Verification performed

- `cargo test --test contract_api` — 8 passed (route/operation parity, inventory,
  served artifact).
- Disposable PostgreSQL `api_v1` tests (in-process router):
  - `account_invitations_provision_one_time_enrollment_and_are_capability_gated`
  - `canonical_edits_handle_revisions_locks_and_preserve_listener_state`
  - `track_filters_sort_and_search_continuation_cover_the_full_catalog`
  - `asset_merge_and_owner_artwork_reads_are_authorized_and_bounded`
  - `prod_administration_responses_validate_against_published_schemas`
  - affected existing suites: `serialized_responses_validate_against_published_openapi_schemas`,
    `browse_search_detail_and_paging_are_bounded`,
    `c6_admin_and_reporting_responses_validate_against_published_schemas`,
    `corrections_export_and_import_are_idempotent_and_conflict_safe`,
    `administrative_accounts_manage_lifecycle_capabilities_and_sessions`,
    `artwork_cache_budget_prunes_retired_variants_and_protects_current`.
- Admin UI: `npm run typecheck`, `npm run lint` (0 errors), `npm test`
  (105 passed), `npm run build`, `npm run contract:check` all pass.

## Remaining gaps

- The Auth UI enrollment screen that consumes an invitation token is outside this
  component boundary; the API endpoint and one-time session contract are
  implemented and tested, and the Admin UI displays the token/path once.
- Supported CLI ergonomics for the new operations are generated from the
  contract but were not separately authored as user-facing commands in this
  increment.
- Real-media/NAS/browser qualification, independent security review and
  publication remain outside this evidence.
