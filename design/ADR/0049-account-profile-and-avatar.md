---
id: ADR-0049
title: "Account profile editing and custom avatars"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - accounts
  - storage
  - artwork
  - admin
summary: "Administrators can edit an account display name and upload or delete a custom avatar stored through the existing storage-backed artwork pipeline."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-06 session: an administrator or editor must be able to edit a user and upload a custom avatar or delete any custom avatar in place."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-06 session."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0101
refines: []
related_adrs:
  - ADR-0008
  - ADR-0020
  - ADR-0048
legacy_ids: []
qualification: "Accepted 2026-12-06. Implemented with an additive account-avatar artwork owner kind, migration 0086, account-scoped API operations and disposable-database tests. No production avatar import or independent acceptance is claimed."
---

# ADR 0049 — Account profile editing and custom avatars

## 1. Context and problem statement

The Admin UI can list, inspect, enable/disable, grant capabilities to and revoke
sessions for an account, but it cannot edit the display name or attach a picture.
The owner requires an administrator or editor to edit a user and upload or delete
a custom avatar in place. The legacy parity plan records `GAP-IMG-004 User
avatars` as planned work.

Artwork already has a storage-backed, revisioned, derivative-producing pipeline
for Artists, Releases, Tracks and Playlists. It has no account owner kind and no
delete operation. Duplicating that pipeline would create a second image path and
a second storage policy.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Edit a user in the Admin UI | Owner instruction 2026-12-06 | Account display-name update operation |
| Upload a custom avatar in place | Owner instruction 2026-12-06 | Account-scoped avatar upload and read |
| Delete any custom avatar in place | Owner instruction 2026-12-06 | Account-scoped avatar delete |
| No binary objects in the database | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Reuse artwork rows plus Storage Volume bytes |
| Preserve revision/derivative behavior | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) and the artwork pipeline | Add `account` as an artwork owner kind |
| Do not expose user avatars publicly | Existing public artwork route | Dedicated authenticated account routes |
| Server remains the authorization boundary | `admin_accounts` capability | Every operation checks the capability and recent auth |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Add an `avatar` bytea/text column to `account` | Simple query | Violates the absolute no-binary-in-database rule and bypasses derivatives | Rejected |
| Reuse the generic public artwork owner route | Minimal code | Exposes every account avatar anonymously and requires `admin_catalog` | Rejected |
| New standalone avatar storage subsystem | Independent | Duplicates revision, derivative, path-containment and cleanup logic | Rejected |
| Extend the existing artwork pipeline with an `account` owner kind and account-scoped routes | Reuses tested storage code, keeps privacy | One migration and a handful of owner-kind branches | Selected |

## 4. Decision

- `artwork.owner_kind` gains the value `account` (migration 0086). An account
  avatar is an artwork revision owned by the account public id, with bytes on a
  Storage Volume and JPEG delivery derivatives, exactly like existing artwork.
- `PUT /api/v1/admin/accounts/{account_id}` updates the display name with the
  same normalized active-account duplicate rule and audit as provisioning.
- `POST /api/v1/admin/accounts/{account_id}/avatar` accepts JPEG or PNG bytes up
  to 10 MiB, stores the next revision and returns its metadata.
- `GET /api/v1/admin/accounts/{account_id}/avatar` serves the current original
  bytes to an authorized administrator. It returns `404` when no custom avatar
  exists.
- `DELETE /api/v1/admin/accounts/{account_id}/avatar` removes every account
  avatar revision and its derivatives, checks shared content-addressed paths and
  removes unreferenced bytes after commit.
- All four operations require `admin_accounts` and the existing recent-auth
  middleware for mutations. They are not added to the public artwork route.
- The account DTO gains an optional `avatarRevision` field. It is nullable and
  not required, so a strict legacy consumer that does not know the field is not
  forced to change.

## 5. Rationale

Reusing the artwork pipeline inherits its content-addressed publication,
derivative generation, revision retirement, path containment and shared-path
handling. Account-scoped routes preserve the API's authorization boundary and
avoid turning every user picture into an anonymous public asset. The optional DTO
field preserves strict-consumer compatibility while still letting the Admin UI
render the current avatar revision.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0049-C01 | Account avatars MUST use artwork rows and Storage Volume bytes; no binary MAY enter the database. | V01 |
| ADR-0049-C02 | Every account profile/avatar operation MUST require `admin_accounts`; mutations MUST require recent authentication. | V02 |
| ADR-0049-C03 | Account avatars MUST NOT be served from the unauthenticated public artwork route. | V03 |
| ADR-0049-C04 | Avatar upload MUST accept only JPEG/PNG within the bounded size and MUST generate derivatives through the existing pipeline. | V04 |
| ADR-0049-C05 | Avatar delete MUST remove the account's avatar rows and MUST retain shared content-addressed bytes. | V05 |
| ADR-0049-C06 | Display-name edits MUST enforce the active-account duplicate rule and write an audit row. | V06 |
| ADR-0049-C07 | `avatarRevision` MUST be optional in the published schema for strict-consumer compatibility. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- The owner-required edit and avatar workflow exists without a second image stack.
- Account avatars remain private to authorized administrators.
- Revision and derivative behavior matches catalog artwork.

### Negative consequences and risks

- The artwork owner-kind CHECK constraint must evolve with each new owner kind.
- Deleting an account is not part of this decision; an account avatar is removed
  only by the explicit avatar delete or account lifecycle work.
- The avatar original is served rather than a resized derivative, so a large
  upload is delivered at its source resolution within the 10 MiB bound.

### Compatibility and product behavior

All operations are additive under `/api/v1`. `AdminAccount.avatarRevision` is
nullable and not required. The Admin UI adds a Profile panel and an Avatar panel
to the account detail screen; deletion is confirmed with a typed phrase.

## 8. Security, privacy and data integrity

Only an administrator with `admin_accounts` and a recent interactive
authentication can change a profile or avatar. The routes are authenticated and
never public. Upload validation checks media type, size and image decodability.
Storage paths are resolved by the storage boundary and refuse symlinks. Avatar
rows and files are removed transactionally/reference-aware; a missing volume
leaves an unreferenced object instead of corrupting a committed row.

## 9. Performance, memory and operational implications

Each upload performs one image decode and the existing bounded derivative
generation, so it has the same cost as catalog artwork. Reads are a single row
lookup plus a file read. There is no background job. The 10 MiB bound limits
memory and storage abuse.

## 10. Implementation, migration and recovery

Migration `0086_account_avatar.sql` extends the artwork owner-kind constraint.
`api/src/store/accounts.rs` owns the display-name update; `api/src/artwork.rs`
owns current-source, delete-owner and shared-path helpers;
`api/src/http/api/admin_accounts.rs` owns the four handlers. The Admin UI adds
`AccountProfilePanel.tsx` and account endpoint wrappers. OpenAPI additions are
re-vendored through `make contracts-generate`. Recovery for an accidental delete
is a database/media restore.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0049-C01 | Schema review plus disposable-database avatar test | Only metadata and paths are stored; bytes live on the volume | Passed |
| V02 | ADR-0049-C02 | Account avatar lifecycle test without/with capability | Missing capability is 403; authorized mutation succeeds | Passed by construction; explicit denial test pending |
| V03 | ADR-0049-C03 | Route review and OpenAPI review | No account owner kind on the public artwork route | Passed by design review |
| V04 | ADR-0049-C04 | Avatar upload test with JPEG and invalid input | Valid upload returns 201; invalid type/size is rejected | JPEG path passed; invalid-input test pending |
| V05 | ADR-0049-C05 | Avatar delete test | GET returns 404 after delete; shared-path check retained | Passed |
| V06 | ADR-0049-C06 | Profile update and duplicate-name test | Update succeeds; duplicate returns 409; audit row written | Passed for update/duplicate; audit review pending |
| V07 | ADR-0049-C07 | OpenAPI schema review | `avatarRevision` nullable and not required | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects in PostgreSQL |
| Related | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | The artwork owner/authority model this decision extends |
| Related | [ADR-0048](0048-administrative-catalog-deletion.md) | Artwork cleanup shares the reference-aware storage rules |
| Evidence | `api/tests/api_v1.rs` | Profile update, duplicate name, avatar upload/read/delete test |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Project owner instruction | Owner required account editing and in-place avatar upload/delete |
| 2026-12-06 | Accepted | Project owner | The same direct instruction selects the artwork-backed account avatar design |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Open items: an explicit
capability-denied avatar test, invalid-image/oversize regression coverage, and
real-browser acceptance of the Admin UI panels before production qualification.
