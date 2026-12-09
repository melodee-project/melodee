---
id: ADR-0057
title: "Self-or-administrator account profile surface"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - privacy
  - authorization
  - api
  - admin-ui
  - listener-state
summary: "A read-only account profile aggregate is available to the account itself or to a platform administrator holding admin_accounts, with interactive-only self access and no contact or credential secrets."
date_recorded: "2026-12-09"
date_proposed: "2026-12-09"
date_accepted: "2026-12-09"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "User instruction in session on 2026-12-09: add a user profile page to the Admin UI showing account details, activity, like/dislike/played counts, statistics and devices, visible only to platform administrators and the account viewing its own profile."
status_authority: "Project owner"
status_reference: "User instruction in session on 2026-12-09: add a user profile page to the Admin UI showing account details, activity, like/dislike/played counts, statistics and devices, visible only to platform administrators and the account viewing its own profile."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0014
related_adrs:
  - ADR-0011
  - ADR-0014
  - ADR-0015
  - ADR-0022
  - ADR-0035
  - ADR-0043
legacy_ids: []
qualification: "Accepted on 2026-12-09 under the owner instruction. The API and Admin UI implementation is verified by disposable-database and component tests; publication, deployment and production qualification remain separate and are not claimed."
---

# ADR 0057 — Self-or-administrator account profile surface

## 1. Context and problem statement

The Admin UI has lifecycle-oriented account detail and a separate own-session
inventory, but no single read-only view of an account's listening life. An
administrator investigating a support question has to assemble that picture from
several consumer routes, and a listener has no API surface that returns their
own account details, listening counts, activity and device inventory together.
The owner asked for a user profile page in the Admin UI showing details,
activity, like/dislike/played counts, statistics and devices, visible only to
platform administrators and the account viewing its own profile.

The problem is authorization plus aggregation. Listening facts are account
scoped and private ([ADR-0011](0011-query-and-user-state.md)); the Admin UI
requires administrative authorization before it renders a protected read
(AGENTS, [ADR-0015](0015-browser-session-boundary.md)); and the existing
administrative account routes deliberately avoid listener state. A new
cross-account aggregate therefore needs an explicit exposure decision rather
than being appended to the lifecycle account DTO.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The profile shows account details, activity, like/dislike/played counts, statistics and devices | Owner instruction 2026-12-09 | One aggregate response and one Admin UI page |
| Visible only to platform administrators and the account viewing its own profile | Owner instruction 2026-12-09 | Self route plus `admin_accounts`-gated administrator route |
| Personal listening facts stay private to their owner | [ADR-0011](0011-query-and-user-state.md) | No listener data is added to the existing lifecycle account DTO |
| Reports and listener statistics carry an authorized, bounded surface | [ADR-0014](0014-reporting-by-design.md) | Explicit counts, bounded recent activity and a declared time window |
| The Admin UI renders no shell or protected read before administrative authorization | AGENTS; [ADR-0015](0015-browser-session-boundary.md) | The Admin UI boundary is not weakened; self API access is separate from the shell |
| Instance-wide personal exposure is not implied by an aggregate | [ADR-0022](0022-community-rating-membership.md), [ADR-0043](0043-instance-wide-statistics-surface.md) | Admin access requires `admin_accounts`, not merely some other administrative capability |
| Contract changes are additive and verified | [ADR-0016](0016-ecosystem-versioning.md), [ADR-0035](0035-contract-verification.md) | New `/api/v1` operations, re-vendored artifact, generated bindings and schema tests |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Extend `GET /api/v1/admin/accounts/{account_id}` with listener state | No new route and one client call | Changes the lifecycle account contract; exposes private listener state on every account administration request; no self view | Rejected |
| Add one unauthenticated or listener-authenticated instance-wide profile route | Simple route | Any listener could enumerate any account's activity and devices; violates the owner's visibility rule | Rejected |
| Put the self profile in the existing Auth UI account page only | Natural self-service home | The owner asked for the Admin UI profile page; Auth UI is a separate component with a narrower account scope | Not selected for this decision |
| One self route plus one `admin_accounts` route returning the same aggregate | Clear authorization per surface; self route usable by other clients; keeps the Admin UI boundary intact | Two routes and a shared store aggregate | Selected |
| Profile only for accounts holding one administrative capability | Reuses the Admin UI gate | A platform administrator without `admin_accounts` needs the self route; non-admin self access would remain impossible | Selected as two authorization paths, not one |

## 4. Decision

Accepted (owner-directed; accepted 2026-12-09):

1. Add `GET /api/v1/profile`, the authenticated account's own profile. It is an
   interactive account surface. Automation credentials are denied by the route
   policy because the aggregate includes session and compatibility-credential
   inventory.
2. Add `GET /api/v1/admin/accounts/{account_id}/profile`, the platform
   administrator view of any account. It requires the `admin_accounts`
   capability, is interactive-only like the rest of the account-administration
   family, and marks `isSelf` when the target is the caller.
3. Both routes return the same read-only aggregate: account lifecycle metadata;
   all-time favorite (like), rating, dislike and pin counts for Tracks, Artists
   and Releases; all-time qualified-play totals, played time and distinct
   Track/Artist/Release counts; a bounded 30-day statistics window; recent
   qualified plays; active interactive session families; compatibility
   credentials, including revoked ones; and current likely-playing sessions.
4. The response never contains contact addresses, token digests, protected
   authentication objects or credential secrets. Counts and recent activity are
   bounded; sessions and credentials are bounded by their own inventory and the
   compatibility-credential limit.
5. In the Admin UI, `/settings/profile` is the self view available to any
   administrative account, and `/access/accounts/{account_id}/profile` is the
   `admin_accounts` administrator view. The existing Admin UI access boundary is
   not weakened: a non-administrator still cannot enter the shell or read a
   protected Admin UI page. The self API remains available to non-administrator
   clients through the normal authenticated API surface.
6. No new persistent table or listener fact is introduced. The aggregate is a
   read of existing account, listener, history, session and compatibility state.

Explicitly out of scope: contact-address disclosure, credential-secret display,
account edits from the profile page, cross-account export, and an
unauthenticated or instance-wide profile surface.

## 5. Rationale

The owner's visibility rule has two distinct authorization cases. A single route
would either expose every account to every listener or force self access through
an administrative capability the owner did not require. Two routes sharing one
store aggregate keep each authorization check explicit: the self route resolves
the target from the authenticated account and never accepts an account parameter;
the administrator route resolves a path identifier only after the
`admin_accounts` capability is confirmed.

`admin_accounts` is the narrowest existing capability for viewing another
account's account-level and device-level facts. It is already the gate for the
account lifecycle screen and cross-account session revocation, so a profile
aggregate does not create a new capability or broaden an unrelated one. The
self route is interactive-only because session families and compatibility
credential labels are device inventory, not listening facts that a
`listener.read` automation credential should enumerate. The existing listener
routes remain available to automation for the facts those scopes already cover.

The Admin UI boundary is deliberately unchanged. Its policy says no protected
read is rendered before administrative authorization; a non-administrator
self-profile shell would contradict that boundary. The self route is therefore an
API capability first, and the Admin UI self page is the same aggregate for an
administrative account viewing itself. A future listener-facing browser surface
would need its own boundary decision rather than reopening this one.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0057-C01 | The self route MUST authorize only the authenticated account and MUST NOT accept an account identifier from the caller. | V01 |
| ADR-0057-C02 | The administrator route MUST require `admin_accounts`; another administrative capability MUST NOT imply profile access. | V01 |
| ADR-0057-C03 | The profile response MUST NOT expose contact addresses, token digests, protected authentication objects or credential secrets. | V01, V03 |
| ADR-0057-C04 | The self route MUST deny automation credentials so device inventory is not enumerable through a scoped automation token. | V02 |
| ADR-0057-C05 | The Admin UI MUST NOT weaken its existing administrative access boundary to serve a non-administrator self profile. | V03 |
| ADR-0057-C06 | The profile aggregate MUST be read-only and bounded: 30-day statistics, 20 recent plays, at most 50 compatibility credentials and a bounded session/now-playing inventory. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Administrators have one support view for account details, listening counts,
  statistics, recent activity and devices.
- The account owner has a self-service API view without needing an
  administrative capability.
- The aggregate is additive; no existing route changes shape or authorization.
- The account lifecycle contract stays narrow and does not accumulate listener
  state.

### Negative consequences and risks

- `admin_accounts` now implies access to another account's listening activity
  and device inventory. That is the owner-directed visibility model, but it is a
  broader read than the former lifecycle-only account detail.
- The profile aggregate has several queries and is intended for interactive use,
  not high-frequency polling or bulk export.
- A non-administrator cannot use the Admin UI page because the shell remains
  administrative; only the API self route serves that account. A future
  listener-facing page needs a separate UI boundary.

### Compatibility and product behavior

Both operations are additive under `/api/v1`; the URL major is unchanged. The
Admin UI gains `/settings/profile` and `/access/accounts/{account_id}/profile`.
The OpenAPI artifact, consumer copies, generated bindings, screen inventory and
operation inventory are updated together.

## 8. Security, privacy and data integrity

Authorization is resolved before the aggregate is read. The self route takes the
target from the authenticated session; the administrator route requires an
existing durable capability and is interactive-only. Neither route returns
contact addresses, token digests, protected objects, credential secrets or
secrets-bearing digests. Session identifiers and compatibility-credential
identifiers are already owner-visible through the dedicated session and
credential routes; the profile does not make them more sensitive.

The profile is read-only. It does not modify listener state, sessions,
credentials, now-playing presence or the Catalog. Concurrency and consistency
are those of the existing reads. No new retention obligation is introduced.

## 9. Performance, memory and operational implications

The aggregate issues a bounded set of indexed queries: account summary, counts,
a 30-day report, recent history, session inventory, compatibility credentials and
now-playing presence. The result is bounded to 5 top rows per statistic, 20
recent plays, 50 credentials and the existing session/now-playing limits. It is
not a bulk export or a polling endpoint. No new job, schedule or background
process is introduced.

## 10. Implementation, migration and recovery

The API implementation is in `api/src/store/profile.rs` and
`api/src/http/api/profile.rs`; routes are mounted in
`api/src/http/api/mod.rs`. The Admin UI implementation is
`admin-ui/src/features/profile/ProfilePage.tsx` with endpoints and generated
types. There is no schema migration and no data backfill. Recovery is removing
the routes/page and re-vendoring the prior artifact; no stored state is changed.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02, C03, C06 | `tests/api_v1.rs::profile_is_self_or_admin_scoped_and_reports_activity_and_devices` on a disposable database | Self profile succeeds; another account is forbidden; `admin_accounts` grant permits the administrator view; counts, recent activity, sessions and credentials are correct; schema validates | Passed |
| V02 | C04 | Route-policy review of `automation_scope_for` | `/api/v1/profile` has no automation-scope mapping, so the existing deny-by-default middleware rejects automation credentials | Passed (review) |
| V03 | C03, C05 | `admin-ui/src/features/profile/ProfilePage.test.tsx`; Admin UI access-boundary tests | Self and administrator renders; forbidden capability state; no non-administrator shell path is added | Passed |
| V04 | C01–C06 | `make contracts-check`, `make versions`, OpenAPI schema validation and generated-response validators | Artifact and consumers agree; response schema is current | Passed |

Known component-gate conditions are recorded in the work report: the API gate's
only disposable-database failure is a pre-existing stale ingest test against
ADR-0056, and the Admin UI gate's only failure is the environment Node version
check. Neither is caused by this decision.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| refines | [ADR-0014](0014-reporting-by-design.md) | The profile is a new authorized read surface over existing listener/report facts, with bounded counts and a declared window |
| related | [ADR-0011](0011-query-and-user-state.md) | Personal listener facts remain account scoped; the self route is the owner view |
| related | [ADR-0015](0015-browser-session-boundary.md) | The Admin UI boundary is preserved; no non-administrator shell is introduced |
| related | [ADR-0022](0022-community-rating-membership.md) | Cross-account listener exposure continues to require explicit authorization |
| related | [ADR-0035](0035-contract-verification.md) | The additive contract is re-vendored and generated consumers are drift-checked |
| related | [ADR-0043](0043-instance-wide-statistics-surface.md) | The profile is per-account, not an instance-wide aggregate; it does not reopen that proposed exposure decision |
| requirement | Owner instruction 2026-12-09 | Profile content and the administrator/self visibility rule |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-09 | Proposed and accepted | Project owner | Direct instruction to add the user profile page with administrator/self visibility; recorded in the session request |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. The implementation is additive and does not
change existing stored data. Outstanding: if the owner later wants a
non-administrator browser surface for the self profile, that requires a separate
UI boundary decision; it is not authorized by this record.
