---
id: ADR-0102
title: "Catalog curation and merges do not require recent-authentication step-up"
status: Superseded
record_kind: decision
scope: component
components:
  - api
categories:
  - security
  - authentication
  - catalog
  - admin
summary: "Administrative catalog curation, merge, lock, alias, review and artwork mutations require an authenticated session with the governing capability rather than a five-minute recent-authentication step-up; recent-authentication step-up remains required for account, security and storage-administration mutations."
date_recorded: "2026-12-22"
date_proposed: "2026-12-22"
date_accepted: "2026-12-22"
date_rejected: null
date_superseded: "2026-12-25"
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-22 session selecting option 2: remove recent-auth step-up from all catalog curation/merge operations (Release merge, Artist merge, Track/Release/Artist edits, locks, aliases, artwork actions), keeping step-up only for account/security/storage-admin actions."
status_authority: "Project owner"
status_reference: "Direct owner instruction in the 2026-12-25 session authorizing ADR-0110 to remove the 5-minute recent-auth step-up everywhere."
supersedes: []
superseded_by:
  - ADR-0110
amends:
  - ADR-0072
  - ADR-0074
  - ADR-0086
  - ADR-0087
amended_by: []
refines: []
related_adrs:
  - ADR-0010
  - ADR-0015
  - ADR-0017
  - ADR-0036
  - ADR-0049
  - ADR-0070
  - ADR-0072
  - ADR-0074
  - ADR-0086
  - ADR-0087
  - ADR-0095
  - ADR-0100
legacy_ids: []
qualification: "Accepted 2026-12-22 by direct owner instruction. API route-policy unit tests and security tests updated; full database-backed suite pending."
---

# ADR 0102 — Catalog curation and merges do not require recent-authentication step-up

## 1. Context and problem statement

The API route middleware previously required a five-minute recent-authentication
step-up (`requires_recent_auth`) for every administrative catalog curation,
merge, lock, alias, review, featured-artist repair and artwork action in
addition to account, security and storage-administration mutations.

In everyday library curation, an already-authenticated administrator routinely
works through Artists and Releases for more than five minutes at a time.
Interrupting Release merges and other catalog curation actions with a
`403 reauthentication_required` modal creates unnecessary friction without
protecting account credentials, authentication methods or storage-volume
boundaries.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Remove recent-auth step-up from catalog curation and merge operations | Owner instruction 2026-12-22 | `requires_recent_auth` no longer gates catalog curation/merge/artwork/review endpoints |
| Keep step-up for account, security and storage-admin actions | Owner instruction 2026-12-22, [ADR-0049](0049-account-profile-and-avatar.md), [ADR-0070](0070-existing-account-invitation-reissue.md), [ADR-0095](0095-public-listener-profiles.md) | `/api/v1/admin/accounts*`, `/api/v1/admin/storage/*`, passkey/contact/token/profile-settings mutations keep the five-minute step-up gate |
| Preserve server-side capability, CSRF, same-origin, optimistic revision and preview-fingerprint checks | [ADR-0015](0015-browser-session-boundary.md), [ADR-0074](0074-artist-merge-with-release-mapping.md), [ADR-0086](0086-standalone-release-merge.md) | Every catalog mutation still enforces `admin_catalog` (or its governing capability), CSRF/origin checks, revision/lock checks, audit logging and merge preview fingerprints |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep five-minute step-up on all catalog curation/merge endpoints | Maximally strict reauthentication | Repeatedly blocks authenticated administrators during normal library curation | Rejected by owner instruction |
| Remove step-up only from Release merge | Smallest policy delta | Leaves Artist merge, Track merge, locks, aliases and artwork actions inconsistent with Release merge | Rejected by owner instruction |
| Extend the step-up window globally to hours | Fewer prompts | Weakens step-up freshness for account, passkey, contact and storage-admin mutations | Rejected by owner instruction |
| Remove step-up from catalog curation/merge operations while keeping five-minute step-up for account, security and storage-admin mutations | Matches risk boundary: smooth catalog curation, strict credential/storage protection | An unattended logged-in admin browser can perform catalog merges until session expiry | Selected |

## 4. Decision

1. **`requires_recent_auth` applies only to account, security and storage-administration mutations.**
   In the API route middleware (`api/src/http/api/mod.rs`), `requires_recent_auth`
   returns `true` for mutating requests under `/api/v1/admin/accounts` and
   `/api/v1/admin/storage/`. Handler-level `require_recent_auth` checks on
   self-service account security endpoints (`/api/v1/auth/passkeys/*`,
   `/api/v1/auth/contacts/*`, `/api/v1/auth/automation-tokens`,
   `/api/v1/profile/settings`, profile avatar mutations) remain unchanged.
2. **Catalog curation, merge, review and artwork mutations no longer require five-minute step-up.**
   Release merge (`ADR-0086`), Artist merge (`ADR-0074`), review bulk-delete
   (`ADR-0072`), featured-artist repair (`ADR-0087`), Track/Release/Artist edits,
   aliases, locks, match decisions, quality reassessment, legacy reconciliation,
   provider circuits and artwork actions rely on an authenticated session with
   the required capability (`admin_catalog` / governing capability), same-origin
   and CSRF verification, preview fingerprints, revision checks and audit logging.
3. **Interactive-only and automation-scope classifications remain explicit.**
   Routes that remain interactive-only or scope-gated keep their existing
   capability and scope enforcement.

## 5. Rationale

Account management, passkey/contact changes, automation-token issuance and
storage-volume configuration alter security boundaries or host filesystem
mounts and warrant five-minute proof of physical presence. Catalog curation
(editing metadata, managing artwork, merging duplicate Releases or Artists) is
the core day-to-day administrative workflow and is already protected by
authentication, capability checks, explicit confirmation dialogs, preview
fingerprints, optimistic revisions and durable audit trails.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0102-C01 | Catalog curation, merge, review, lock, alias and artwork mutations MUST NOT require five-minute recent-authentication step-up when invoked by an authenticated administrator with the governing capability. | V01 |
| ADR-0102-C02 | Account administration (`/api/v1/admin/accounts*`), storage administration (`/api/v1/admin/storage/*`) and account-security self-service mutations MUST continue to require five-minute recent interactive authentication. | V02 |
| ADR-0102-C03 | Catalog mutations MUST retain capability enforcement, same-origin/CSRF checks, revision/fingerprint validation and operations audit logging. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Administrators can merge Releases and Artists, repair featured artists, and
  manage locks, aliases and artwork without re-authenticating every five minutes.
- High-risk security and storage operations retain the strict five-minute
  step-up requirement.

### Negative consequences and risks

- An unlocked browser with an active admin session can execute catalog merges
  or bulk review deletes without an additional passkey/email step-up prompt.
  Operators should still lock unattended workstations.

### Compatibility and product behavior

No `/api/v1` paths, payloads or error shapes change. Clients that already handle
`403 reauthentication_required` continue to do so for account, security and
storage-admin routes.

## 8. Security, privacy and data integrity

Server-side session validation, capability checks (`admin_catalog`,
`admin_accounts`, `admin_storage`), CSRF/same-origin checks, preview
fingerprints and audit logging remain intact. No credentials or secrets are
affected.

## 9. Performance, memory and operational implications

No runtime overhead; slightly fewer step-up round trips during catalog curation.

## 10. Implementation, migration and recovery

No database migration is required. Updating `requires_recent_auth` in
`api/src/http/api/mod.rs` takes effect immediately on API restart. Reinstating
step-up on any route is a single-line route-policy change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0102-C01 | `recent_auth_tests` in `api/src/http/api/mod.rs` | Catalog curation/merge routes return `false` from `requires_recent_auth` | Updated and passed in `cargo test --lib` |
| V02 | ADR-0102-C02 | `recent_auth_tests` and `api/tests/security.rs` | Account and storage admin mutations return `true` from `requires_recent_auth` and reject stale sessions with `403 reauthentication_required` | Updated; unit tests passed |
| V03 | ADR-0102-C03 | Existing capability, CSRF, revision and merge-fingerprint tests | Unauthorized/stale-fingerprint writes remain refused | Unchanged |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0072](0072-review-queue-linked-track-deletion.md) | Removes five-minute recent-auth step-up requirement from review bulk-delete (`ADR-0072-C05`) |
| Amends | [ADR-0074](0074-artist-merge-with-release-mapping.md) | Removes five-minute recent-auth step-up requirement from Artist merge (`ADR-0074-C09`) |
| Amends | [ADR-0086](0086-standalone-release-merge.md) | Removes five-minute recent-auth step-up requirement from standalone Release merge (`ADR-0086-C04`) |
| Amends | [ADR-0087](0087-featured-artist-title-normalization.md) | Removes five-minute recent-auth step-up requirement from featured-artist Release repair |
| Related | [ADR-0036](0036-passkey-browser-boundary.md) | Step-up dialog behavior remains unchanged for routes that still return `403 reauthentication_required` |
| Related | [ADR-0049](0049-account-profile-and-avatar.md) | Account profile/avatar mutations retain five-minute step-up |
| Related | [ADR-0070](0070-existing-account-invitation-reissue.md) | Account invitation re-issue retains five-minute step-up |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-22 | Proposed & Accepted | Project owner | Direct owner instruction selecting option 2: remove recent-auth step-up from catalog curation/merge operations while keeping it for account/security/storage-admin actions |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. No outstanding decisions remain.
