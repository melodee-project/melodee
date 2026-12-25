---
id: ADR-0110
title: "Remove five-minute recent-authentication step-up across API endpoints"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - security
  - authentication
  - admin
summary: "All authenticated interactive endpoints rely on active session validation, CSRF/same-origin checks and server-side capabilities without a five-minute recent-authentication step-up gate; scoped automation credentials remain excluded from interactive-only routes."
date_recorded: "2026-12-25"
date_proposed: "2026-12-25"
date_accepted: "2026-12-25"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction in the 2026-12-25 session selecting option 1: remove the 5-minute recent-auth step-up check everywhere and rely on the active interactive session, CSRF/origin, and capability checks."
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-25 session."
supersedes:
  - ADR-0102
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0015
  - ADR-0036
  - ADR-0049
  - ADR-0070
  - ADR-0095
  - ADR-0102
legacy_ids: []
qualification: "Accepted 2026-12-25 by direct owner instruction. Verified by API unit tests (`recent_auth_tests`), DB-backed security and integration suites, and `scripts/adr.py check`."
---

# ADR 0110 — Remove five-minute recent-authentication step-up across API endpoints

## 1. Context and problem statement

[ADR-0102](0102-catalog-curation-without-recent-auth-step-up.md) removed the
five-minute recent-authentication step-up (`requires_recent_auth`) from
catalog curation and merge routes while leaving the five-minute freshness gate
active on `/api/v1/admin/accounts*`, `/api/v1/admin/storage/*`, and
handler-level `require_recent` calls (including automation-token / Personal
Access Token issuance, account contacts, passkeys, identities, compatibility
credentials, Google account links, device approvals, and profile/avatar edits).

In normal usage, an already signed-in administrator trying to issue an
Automation Credential (Personal Access Token) or adjust account/profile/storage
settings after more than five minutes is interrupted by `403
reauthentication_required` ("Confirm your identity to continue"). The owner
directed removing this five-minute step-up gate everywhere and relying on the
active interactive session, CSRF/same-origin checks, and server-side capability
checks instead.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Remove 5-minute step-up everywhere | Direct owner instruction, 2026-12-25 | Neither `requires_recent_auth` nor `require_recent` enforces a 5-minute age window |
| Preserve interactive-only boundary vs automation tokens | [ADR-0015](0015-browser-session-boundary.md), [ADR-0109](0109-curation-admin-surface-and-contracts.md) | `require_recent` still rejects automation credentials (`automation_scopes.is_some()` or absent interactive session) |
| Preserve capability, CSRF, same-origin, and audit controls | [ADR-0015](0015-browser-session-boundary.md), [ADR-0049](0049-account-profile-and-avatar.md), [ADR-0070](0070-existing-account-invitation-reissue.md) | All authorization capabilities (`admin_accounts`, `admin_storage`, etc.) and origin checks remain unchanged |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Retain 5-minute step-up (status quo under ADR-0102) | Prompts for fresh proof after 5 minutes on security/storage/PAT routes | Blocks already-signed-in users issuing PATs or changing account/storage settings | Rejected by owner instruction |
| Make step-up opt-in via environment variable | Configurable per deployment | Leaves extra conditional auth mode to maintain and test | Rejected by owner instruction |
| Remove step-up only on PAT/profile/admin routes | Smaller surface change | Still interrupts authenticated users managing passkeys or contacts | Rejected by owner instruction |
| Remove 5-minute step-up everywhere while keeping interactive-session, CSRF/origin, and capability checks | Consistent, frictionless authenticated session UX with intact session/scope boundaries | Long-lived open sessions can perform security/account mutations without re-prompting until session expiry/logout | Selected |

## 4. Decision

1. **`requires_recent_auth` returns `false` across all routes.**
   Route middleware in `api/src/http/api/mod.rs` no longer rejects requests with
   `403 reauthentication_required` based on session age.
2. **`require_recent` enforces an active interactive session without an age limit.**
   Handler-level `require_recent` calls verify that an interactive session
   established the caller (`session_authenticated_at.is_some()` and
   `automation_scopes.is_none()`), returning `403 forbidden` when called with a
   scoped automation token / PAT instead of `403 reauthentication_required` for
   session age.
3. **Interactive-only isolation, capabilities, and CSRF/same-origin checks remain intact.**
   Automation credentials continue to be barred from `/api/v1/admin/accounts*`,
   `/api/v1/admin/storage/*`, automation-token management, passkeys, contacts,
   identities, compatibility credentials, and profile/avatar mutations.

## 5. Rationale

An active browser or native interactive session is already authenticated with
server-side session state, CSRF/same-origin enforcement, and explicit account
capabilities. Removing the five-minute freshness timer eliminates repeated
`reauthentication_required` interruptions without weakening the boundary between
human sessions and scoped automation credentials.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0110-C01 | Authenticated interactive sessions MUST NOT be rejected with `403 reauthentication_required` solely due to session age on any API endpoint. | V01 |
| ADR-0110-C02 | Scoped automation credentials (PATs) MUST continue to be rejected (`403 forbidden`) from interactive-only account, security, token-issuance, profile, and storage-administration mutations. | V02 |
| ADR-0110-C03 | Capability checks, CSRF/same-origin verification, and operations audit logging MUST remain enforced on all mutations. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Already signed-in users can issue Automation Credentials / PATs, adjust
  profile/account/storage settings, and manage contacts or passkeys without
  being forced through a 5-minute re-authentication modal.

### Negative consequences and risks

- While an interactive session remains open and valid, it can perform sensitive
  account, credential, or storage actions without a fresh passkey or magic-link
  prompt. Users should lock unattended devices and sign out on shared machines.

### Compatibility and product behavior

No `/api/v1` endpoints, request formats, or success responses change. Existing
UI error handling for `reauthentication_required` remains harmlessly dormant.

## 8. Security, privacy and data integrity

Server-side session validation, capability checks, same-origin/CSRF checks,
automation scope enforcement, and audit logging remain unchanged.

## 9. Performance, memory and operational implications

Zero performance cost; removes time-window rejections on interactive sessions.

## 10. Implementation, migration and recovery

No database schema change is required. Rebuilding/restarting the API applies
the updated `require_recent` and `requires_recent_auth` checks immediately.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0110-C01 | `recent_auth_tests`, `api/tests/security.rs`, and aged-session checks in `api/tests/api_v1.rs` | Aged interactive sessions pass interactive/profile/PAT/contact/admin writes without `403 reauthentication_required` | Updated and run |
| V02 | ADR-0110-C02 | `api/tests/security.rs` and `api/tests/api_v1.rs` | Scoped automation tokens remain rejected (`403`) on interactive-only routes | Passed |
| V03 | ADR-0110-C03 | Existing capability, CSRF, and audit log tests | Unauthorized callers remain denied | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Supersedes | [ADR-0102](0102-catalog-curation-without-recent-auth-step-up.md) | Replaces the partial removal of step-up with full removal across all endpoints |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Interactive browser session and same-origin/CSRF enforcement remain unchanged |
| Related | [ADR-0036](0036-passkey-browser-boundary.md) | Browser passkey ownership unchanged |
| Related | [ADR-0049](0049-account-profile-and-avatar.md) | Profile and avatar capability/session rules unchanged aside from removing 5-minute step-up |
| Related | [ADR-0070](0070-existing-account-invitation-reissue.md) | Account invitation reissue remains interactive-session and `admin_accounts`-gated |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-25 | Proposed & Accepted | Project owner | Direct owner instruction in the 2026-12-25 session selecting option 1: remove the 5-minute recent-auth step-up check everywhere and rely on active interactive session, CSRF/origin, and capability checks |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. No outstanding decisions remain.
