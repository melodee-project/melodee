---
id: ADR-0095
title: "Opt-in public listener profiles and self-service profile settings"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - auth-ui
  - distribution
categories:
  - accounts
  - privacy
  - api-contract
  - browser-security
  - public-profile
  - auth-ui
summary: "An account owner can opt in to a public listener profile at /user/<profile-key> or /user/<verified-email>; the API exposes a bounded public-safe projection, self-service settings and avatar controls, and the Auth UI serves the anonymous page."
date_recorded: "2026-12-18"
date_proposed: "2026-12-18"
date_accepted: "2026-12-18"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-18 session: 'Proceed to fully and completely implement this. Include the API endpoints (don't implement these edits in this application as this is the admin ui, user profile editing will be done in a user facing application via the Melodee API) to be able to toggle public visbility, edit user tagline, change displayname, option to display user email, ability to set a user URL and option to display user URL, and edit any other property you are display in on the user profile. I wan this profile url to be visible at \"https:<server-domain>/user/<user-api-key>\" and \"https://<server-domain>/user/<user-email-address>\"'"
status_authority: "Project owner"
status_reference: "Same owner instruction in the 2026-12-18 session selecting the public-listener-profile surface and its editable properties."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0002
  - ADR-0008
  - ADR-0010
  - ADR-0015
  - ADR-0016
  - ADR-0032
  - ADR-0033
  - ADR-0034
  - ADR-0049
  - ADR-0057
  - ADR-0082
legacy_ids: []
qualification: "Accepted on 2026-12-18 as a direct owner instruction. Implementation and verification are recorded in sections 10 and 11; no release, production deployment or publication is authorized by this record alone."
---

# ADR 0095 — Opt-in public listener profiles and self-service profile settings

## 1. Context and problem statement

The private account profile surface added by ADR-0057 is deliberately authenticated
and includes session, compatibility-credential and device inventory. It cannot be
published as-is: a public page must never expose that inventory or the account's
unrelated contact addresses. The owner asked for a public listener profile at
`/user/<user-api-key>` and `/user/<user-email-address>` with owner-controlled
visibility, tagline, display name, email display, a user-supplied website URL with
its own display switch, and editability of every displayed personal property. The
owner explicitly excluded implementing the editing forms in the Admin UI; the
endpoints are the contract for a user-facing application.

This is a new public exposure surface. It needs an explicit opt-in, a
purpose-built public projection, stable non-secret identifiers, a public page that
does not load account state, and routing/logging treatment for email and profile
identifiers in URLs.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Owner controls public visibility and profile properties | Owner instruction 2026-12-18 | Self-service settings plus an opt-in flag, default private |
| Public URL is `/user/<user-api-key>` and `/user/<verified email>` | Owner instruction 2026-12-18 | Stable profile key plus verified-email resolution |
| Display name, tagline, email display, website URL and avatar are editable | Owner instruction 2026-12-18 | Settings and avatar update operations; no private-field leakage |
| Every displayed personal property is owner-editable | Owner instruction 2026-12-18 | Profile settings cover the personal fields; listening facts and public playlists are derived from opt-in state |
| Do not implement editing in the Admin UI | Owner instruction 2026-12-18 | Admin UI editing remains out of scope; API is the contract |
| Private profile inventory must not become public | ADR-0057, ADR-0010, ADR-0015 | Public projection excludes contacts, devices, sessions, credentials and now-playing |
| No binary objects in the database | ADR-0008, ADR-0049, ADR-0082 | Avatar reuse of the artwork/Storage Volume pipeline |
| Browser sessions are HttpOnly and unauthenticated pages carry no credential | ADR-0015, ADR-0032, ADR-0033, ADR-0034 | Public page is an anonymous Auth UI route with no session or capability fetch |
| `GET /api/v1/public/*` is the existing anonymous API prefix | Current API route policy | Public profile falls under the same public prefix and rate-limit pattern |
| Email and identifiers must not leak into logs | Existing share-token redaction and edge route classes | Redact profile identifiers in API logs and route-class-log `/user/` |
| Contract changes are additive under `/api/v1` and re-vendored | ADR-0016 | New operations and schemas only; no removed or redefined operation |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Expose the existing `Profile` aggregate publicly with redaction | Reuses the DTO | Easy to miss private fields; loads devices/credentials; embeds account inventory in a public data path | Rejected |
| Make the public profile a kind of public share token | Reuses share mechanics | Shares are target-scoped, expiring and revocable; a profile is a stable owner surface and would need a second token model | Rejected |
| Use an existing authentication credential as the URL key | No new identifier | Publishing a live credential in a URL is unsafe and contradicts ADR-0010/0015 | Rejected |
| Stable random non-secret profile key plus verified-email resolution | Safe public identifier, shareable URL, email URL support | Needs migration/backfill and explicit privacy controls | **Selected** |
| Add editing to the Admin UI | One UI in this repository | Owner explicitly excluded it; Admin UI is administrative | Rejected |

## 4. Decision

1. **Opt-in public profile.** Each account has one profile-settings row, created
   for every account and backfilled by migration. `isPublic` defaults to `false`.
   No profile is anonymously reachable until the owner opts in.
2. **Stable public identifiers.** Every account receives a random 128-bit
   `profileKey` (32 lowercase hexadecimal characters). It is a public identifier,
   not an authentication credential, and is stable until the account is deleted.
   The public API accepts the profile key, the account public id or a verified,
   active email contact of the account. A private, disabled or unknown account is
   always `404` with the same response shape.
3. **Self-service settings.** `GET /api/v1/profile/settings` returns the owner's
   profile key, canonical profile path, email path when one is selected,
   visibility, display name, tagline, email-display flag, selected verified email,
   website URL, website-display flag, avatar revision and update time.
   `PATCH /api/v1/profile/settings` updates `isPublic`, `displayName`, `tagline`,
   `showEmail`, the selected verified `email`, `websiteUrl` and `showWebsiteUrl`.
   Both are interactive-only; the mutation requires recent interactive
   authentication. Display-name uniqueness matches the active-account rule.
   The selected email must be an active verified contact. Website URLs are
   bounded, absolute HTTP(S) URLs without credentials. Mutations are audited.
4. **Avatar controls.** The existing self avatar read remains; `POST` and `DELETE`
   on `/api/v1/profile/avatar` let the owner upload or remove the avatar used by
   the public profile. They require recent authentication and use the existing
   artwork/Storage Volume pipeline, not a database binary.
5. **Public projection.** `GET /api/v1/public/profiles/{identifier}` returns a
   purpose-built public document: display name, tagline, creation time, the
   selected email only when `showEmail` is on, the website URL only when
   `showWebsiteUrl` is on, avatar URL, all-time qualified-play totals, a bounded
   30-day listening report with top Tracks/Artists/Releases, recent qualified
   plays, and the account's active public playlists. It never includes contacts
   (other than the selected displayed email), devices, sessions, compatibility
   credentials, now-playing presence, favorites, ratings, dislikes, pins,
   capabilities, status or account settings. `GET
   /api/v1/public/profiles/{identifier}/avatar` serves the account avatar only
   when the profile is public and the avatar exists, with `no-store`.
6. **Public page.** The Auth UI serves `/user/{identifier}` anonymously, outside
   the session/capability provider tree. It fetches only the public profile
   endpoint with credentials omitted, does not persist the identifier, renders a
   single unavailable state for unknown/private profiles, keeps the existing
   noindex policy, and offers a share action that copies the canonical profile-key
   URL. It includes no account editing surface.
7. **Edge and logging.** `/user/` routes to the Auth UI and
   `/api/v1/public/profiles/` routes to the API with a per-source rate limit. The
   edge logs only a route class, and API access logs redact the identifier segment
   so email addresses and profile keys do not enter logs. Email resolution is
   available for a public profile whenever the email is an active verified
   contact, independent of whether the email is displayed on the page; the display
   flag controls what the page reveals.
8. **Admin UI boundary.** No profile-editing UI is added to the Admin UI. The
   Admin UI only receives the regenerated contract artifacts like every other
   consumer.

Out of scope: account deletion, following/follower relationships, public
playlist detail pages, public audio streaming through a profile, search-engine
indexing, profile-key rotation, and portability of public-profile settings.

## 5. Rationale

A public page cannot be a redacted view of the private aggregate because the
aggregate is designed around device and session inventory. A separate projection
with an explicit allowlist of fields is the only structure that keeps future
private fields from silently appearing publicly. Opt-in visibility plus per-field
email/website switches let the owner choose exposure without weakening the
existing account security boundary.

A random non-secret profile key gives a stable, shareable URL without putting a
session, automation or compatibility credential into a link. Accepting the
account public id as well covers the owner's "user-api-key" naming, while the
verified-email route matches the requested email URL without allowing an
unverified or retired address to resolve. Redacting the identifier in logs and
using a route class at the edge prevents the email or key from becoming log
material.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0095-C01 | `isPublic` MUST default to false; unknown, private and disabled accounts MUST be indistinguishable (`404`) on public routes. | V01 |
| ADR-0095-C02 | The public projection MUST NOT expose contacts other than the selected displayed email, devices, sessions, compatibility credentials, now-playing presence, favorites, ratings, dislikes, pins, capabilities, status or account settings. | V01, V02 |
| ADR-0095-C03 | The profile key MUST be a stable non-secret public identifier, never an authentication credential; resolution MUST accept the profile key, account public id or an active verified email contact and MUST NOT resolve unverified or retired contacts. | V03 |
| ADR-0095-C04 | Settings endpoints MUST be interactive-only; mutations MUST require recent interactive authentication; display-name uniqueness and audit MUST apply; the selected email MUST be a verified active contact; website URLs MUST be bounded absolute HTTP(S) URLs without credentials. | V04 |
| ADR-0095-C05 | Avatar upload/delete MUST use the existing artwork/Storage Volume boundary, MUST require recent authentication and MUST NOT store binary data in PostgreSQL; public avatar delivery MUST be profile-scoped and `no-store`. | V05 |
| ADR-0095-C06 | The public Auth UI route MUST make no session/capability/protected request, MUST use credentials-omitted public reads, MUST not persist the identifier, MUST keep noindex and MUST show one unavailable state for private/unknown profiles. | V06 |
| ADR-0095-C07 | The edge MUST route `/user/` to the Auth UI and `/api/v1/public/profiles/` to the API with a per-source limit; `/user/` and the API identifier MUST not be logged raw. | V07 |
| ADR-0095-C08 | The contract change MUST be additive under `/api/v1`; Admin UI MUST NOT gain a profile-editing form in this change; consumers MUST re-vendor and regenerate. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Listeners can share a stable public profile key URL or verified email URL.
- Owners can control visibility and every personal field shown on the page.
- The public page cannot accidentally inherit device/session inventory.
- No authentication credential is published or repurposed as a URL key.

### Negative consequences and risks

- The email URL contains the email address and therefore must be shared
  deliberately; logs and the edge route class are redacted, but the browser URL
  itself is not secret.
- A public profile exposes listening facts chosen by its owner; opting out removes
  the page immediately but previously copied content can still exist outside
  Melodee.
- The profile key is stable and non-secret; it cannot be used as an authorization
  factor.
- The new route and table add a small migration and contract surface.

### Compatibility and product behavior

Additive `/api/v1` operations and schemas under ADR-0016; no published operation
or field is removed or redefined. The Admin UI receives the same contract artifact
but no editing form. Public routes are anonymous; existing authenticated routes
keep their authorization. No release, publication or production deployment is
authorized by this record.

## 8. Security, privacy and data integrity

The public projection is an explicit allowlist, not a filter over the private
aggregate. Public reads are unauthenticated and rate-limited at the edge; unknown,
private and disabled accounts return the same `404`. Settings and avatar
mutations require an interactive session and recent authentication. Display-name
updates reuse the active-account duplicate rule and audit. Email selection is
validated against the account's active verified contacts; retiring the selected
contact clears the selection and disables email display in the same transaction.
Website URLs reject non-HTTP(S) schemes and embedded credentials. No secret,
token digest, protected authentication object or binary object is stored in the
new table; avatars remain Storage Volume artwork. The profile key is random but
non-secret. Email/profile identifiers are redacted from API logs and never
appear in the edge access log, which records only a route class.

## 9. Performance, memory and operational implications

The public page makes one bounded public profile request and conditionally one
avatar request. The profile query uses a bounded 30-day report, five top rows per
kind, 20 recent plays and 20 public playlists. The public request is rate-limited
per source at the edge; the API has no per-IP limiter, matching the existing
public-share convention. The migration adds one table, one unique index and a
small trigger/backfill. No background job, new service or cache is introduced.
Public responses are `no-store` so an owner's opt-out takes effect on the next
request.

## 10. Implementation, migration and recovery

- Migration `0108_account_public_profile.sql` creates the settings table, backfills
  every existing account with a random profile key, and installs an account-insert
  trigger so later accounts receive a key.
- Store: `api/src/store/public_profile.rs` owns settings, the public lookup and
  the public projection; `api/src/store/accounts.rs` exposes the existing
  display-name transaction helper; `api/src/auth/magic_link.rs` clears a selected
  public email when that contact is retired.
- API: self settings/avatar handlers in `api/src/http/api/profile.rs`; public
  projection and public avatar handlers in `api/src/http/api/public_profile.rs`.
- Auth UI: anonymous `/user/:identifier` route and page under
  `auth-ui/src/routes/`, with a small public API module and scoped styling.
- Distribution: `/user/` and `/api/v1/public/profiles/` routes in the production
  and development edge templates, plus the Auth UI internal nginx templates.
- Contract: new operations/schemas in `api/openapi/v1/openapi.json`, re-vendored
  and regenerated with `make contracts-generate`.
- Recovery: the profile-settings table is forward-only; disabling `isPublic`
  immediately hides the profile. The profile key is stable and is not rotated by
  this change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02 | API test covering default private, public toggle, unknown/private/disabled 404 and absence of private fields | Public response contains only the allowlisted fields | Planned |
| V02 | C02 | API test with favorites, ratings, sessions and compatibility credentials present | None appear on the public response | Planned |
| V03 | C03 | API test resolving by profile key, account public id and verified email; unverified/retired email 404 | All requested identifiers resolve; invalid contacts do not | Planned |
| V04 | C04 | API test for settings update, recent-auth denial, duplicate display name, invalid email/URL and audit | Validation and audit behave as specified | Planned |
| V05 | C05 | API test for self avatar upload/delete and public avatar scoping; schema review | Bytes use artwork storage; public avatar 404 when private/absent | Planned |
| V06 | C06 | Auth UI test for anonymous public route, no session/capability calls, unavailable state and no storage | Only the public profile endpoint is called; no protected request | Planned |
| V07 | C07 | Edge route/config tests and API log-redaction tests | `/user/` reaches Auth UI; profile API is rate-limited; identifiers are redacted | Planned |
| V08 | C08 | `make contracts-generate`/`contracts-check`, consumer gates and Admin UI review | Additive contract, no Admin UI profile editor | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Additive contract operations under `/api/v1` |
| Related | [ADR-0057](0057-self-or-administrator-account-profile.md) | Private self/admin profile remains separate; public projection is new |
| Related | [ADR-0049](0049-account-profile-and-avatar.md), [ADR-0082](0082-additive-client-context-mix-filters-and-self-avatar.md) | Account artwork and self avatar storage reused |
| Related | [ADR-0010](0010-native-authentication.md), [ADR-0015](0015-browser-session-boundary.md), [ADR-0032](0032-boundary.md), [ADR-0033](0033-web-stack.md), [ADR-0034](0034-browser-security.md) | Auth UI remains headless-API-backed, anonymous pages carry no credentials, and browser security boundaries remain |
| Related | [ADR-0002](0002-origin-and-storage.md), [ADR-0008](0008-headless-services-and-storage-boundary.md) | Same-origin edge routing and storage boundary |
| Evidence | `auth-ui/src/routes/PublicProfilePage.tsx`, `api/src/http/api/public_profile.rs`, `api/migrations/0108_account_public_profile.sql` | Implementation and verification locations |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-18 | Proposed | Coding agent | Written from the owner's direct instruction to implement the public profile, endpoints and editable properties |
| 2026-12-18 | Accepted | Project owner | Direct owner instruction selecting the public profile surface, its edit properties and the two URL forms; Admin UI editing explicitly excluded |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. The owner's instruction is the decision authority;
implementation details are in section 10 and verification is in section 11. No
production deployment or release is authorized by this record.
