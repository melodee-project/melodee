---
id: ADR-0017
title: "Session refresh for long-lived playback"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - auth-ui
  - cli
categories:
  - sessions
  - authentication
  - security
summary: "One opaque session credential with a 15-minute access window and a 90-day refresh window, rotated transactionally with replay detection."
date_recorded: "2026-12-05"
date_proposed: null
date_accepted: null
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0015
related_adrs:
  - ADR-0015
  - ADR-0030
legacy_ids:
  - "api/0011"
  - "api/0008-session-refresh (pre-renumbering alias)"
  - "design/adr/api/0011-session-refresh.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date was not recorded. It was renumbered from a duplicate API ADR 0008 before migration; pre-renumbering references to ADR 0008 concerning session refresh mean this record. The original acceptance date, approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0017. Independent security review remains pending as recorded."
---

# ADR 0017 — Session refresh for long-lived playback

> **Numbering note.** This record was originally filed as a second "ADR 0008",
> colliding with the API record for statistics and reporting (now
> [ADR-0014](0014-reporting-by-design.md)). It was renumbered to API 0011 before
> migration and is now global ADR-0017. References to "ADR 0008" in
> pre-renumbering evidence snapshots that concern session refresh mean
> **ADR-0017**, this record.

## 1. Context and problem statement

Long-lived playback clients need a usable session for far longer than a short
access window allows, without storing a permanent credential and without a second
credential store. A session that is only valid for 15 minutes forces either
constant re-authentication or a long-lived token that cannot be rotated safely.

The existing durable session engine already stores only SHA-256 digests, uses
session families as the revocation unit and serializes concurrent rotation on the
session row. The question was whether refresh needs its own token type and
lifecycle or whether the same credential can carry two validity windows.

The original creation date of this record is not recorded; it was committed to this repository on 2026-12-05 and refines [ADR-0015](0015-browser-session-boundary.md)
(the browser session boundary). It is a legacy record migrated to the flat ADR
repository; its original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Long-lived playback must work without permanent credentials | Recorded context in this ADR | A refresh window exists, but rotation replaces the credential |
| Session state must remain in the existing durable engine | Recorded rationale in this ADR | One credential type; no second credential store or service |
| Only digests may be stored | Recorded security properties in this ADR | 256-bit random credential with only its digest persisted |
| Concurrent refresh must not produce two valid successors | Recorded security properties in this ADR | Rotation is transactional and one concurrent request wins |
| A consumed credential must be detectable | Recorded security properties in this ADR | Replay evidence revokes the session family |
| Disabled accounts must not refresh | Recorded security properties in this ADR | Refresh checks current account status |
| Authorization must reflect current capabilities | Recorded security properties in this ADR | Every request re-reads session/family state and re-evaluates scopes |
| Browser cookie and CSRF behavior must stay intact | Recorded rationale in this ADR; [ADR-0015](0015-browser-session-boundary.md) | The replacement credential is also set as the `HttpOnly` session cookie |
| Explicit limitations must be visible | Recorded limitations in this ADR | No 30-day idle timer, no OAuth/OIDC compliance claim |

## 3. Alternatives considered

The original record states its alternatives and limitations explicitly; they are
preserved here.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Separate refresh token with its own lifecycle | Familiar OAuth-style split | Duplicates the same lifecycle without adding a security property the family/rotation model does not already provide; adds a second credential store or service | Rejected |
| Long-lived single credential with no rotation | Simplest client behavior | A stolen credential stays valid for its whole lifetime with no replay evidence | Rejected |
| Short access window with a separate 30-day idle timer | Explicit inactivity policy | A separate idle timer is not implemented; inactivity is the access window plus client refresh behavior | Not implemented, recorded as an explicit limitation |
| Step-up to a full OAuth/OIDC authorization server | Standard compliance story | Not claimed or required; would add scope far beyond playback refresh | Not adopted; no compliance claim is made |
| Tolerate concurrent refresh attempts and issue both successors | Fewer client failures | Would leave two valid credentials, defeating rotation | Rejected: concurrent refresh fails safe by revoking the family |
| One opaque family credential with a 15-minute access window and a 90-day refresh window, rotated transactionally | Reuses the durable engine; no second store; replay detection | The stored credential must be treated with refresh-token care | Selected |

## 4. Decision

Keep one opaque session credential per interactive session family. The same
credential has two validity windows:

- **access window:** 15 minutes (`auth_session.rotate_at`); normal API and stream
  requests reject it after this point;
- **refresh window:** 90 days (family `absolute_expiry`); `POST /auth/refresh`
  accepts it until then and atomically rotates it.

The replacement credential is returned once in the response and set as the
`HttpOnly` session cookie. The consumed credential becomes replay evidence.

### Security properties

- 256-bit random credential; only the digest is stored.
- Rotation is transactional and one concurrent request wins.
- Presenting a consumed credential revokes the family (`ReplayDetected`).
- Refresh checks current account status; disabled accounts cannot refresh.
- Refreshed requests still evaluate current account capabilities and scopes.
- Access-token revocation is immediate for new requests because every request
  re-reads session/family state. An already-open ranged response is not
  retroactively truncated.
- Access lifetime is not extended by rotation; the family absolute expiry is
  preserved.

### Explicit limitations

- Inactivity limit is the access window plus client refresh behavior; a separate
  30-day idle timer is **not** implemented.
- The credential is both access and refresh material, so a client must treat its
  stored value with refresh-token care.
- No OAuth/OIDC compliance claim is made.
- Clients must serialize refresh (single-flight); two concurrent refreshes revoke
  the family by replay detection as a deliberate fail-safe.
- Physical Android Auto/MeloAmp qualification remains external.

### Configuration

Constants live in `api/src/auth/mod.rs`:
`DEFAULT_SESSION_ROTATION_MS = 15 min`,
`DEFAULT_SESSION_ABSOLUTE_MS = 90 days`. Browser cookie expiry uses the absolute
window; bearer authentication uses the access window.

## 5. Rationale

Recorded rationale: the existing durable session engine already stores only
SHA-256 digests, uses session families as the revocation unit and serializes
concurrent rotation on the session row. Reusing it avoids a second credential
store or service and keeps browser cookie/CSRF behavior intact. A separate
refresh token would duplicate the same lifecycle without adding a security
property that the family/rotation model does not already provide.

Inferred from the recorded decision text: two validity windows on one credential
give clients a long usable session while bounding the exposure of any single
presentation, and treating the consumed credential as replay evidence turns a
stolen-and-reused credential into a family-wide revocation event rather than a
silent second session.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0017-C01 | Each interactive session family MUST use one opaque session credential; the decision MUST NOT introduce a second credential store or refresh-token service. | V01 |
| ADR-0017-C02 | The access window MUST be 15 minutes (`auth_session.rotate_at`), and normal API and stream requests MUST reject the credential after it. | V02 |
| ADR-0017-C03 | The refresh window MUST be 90 days (family `absolute_expiry`), and `POST /auth/refresh` MUST accept the credential until then and rotate it atomically. | V03 |
| ADR-0017-C04 | The replacement credential MUST be returned once and set as the `HttpOnly` session cookie; the consumed credential MUST become replay evidence. | V03 |
| ADR-0017-C05 | The credential MUST be 256-bit random and only its digest MAY be stored. | V04 |
| ADR-0017-C06 | Rotation MUST be transactional with exactly one winner among concurrent requests. | V04 |
| ADR-0017-C07 | Presenting a consumed credential MUST revoke the family with `ReplayDetected`. | V05 |
| ADR-0017-C08 | Refresh MUST check current account status; a disabled account MUST NOT refresh. | V05 |
| ADR-0017-C09 | Every request MUST re-read session/family state and re-evaluate current capabilities and scopes, so revocation takes effect for new requests immediately. | V06 |
| ADR-0017-C10 | Rotation MUST NOT extend the access lifetime or the family absolute expiry. | V03 |
| ADR-0017-C11 | Clients MUST serialize refresh (single-flight); concurrent refresh MUST fail safe by revoking the family. | V07 |
| ADR-0017-C12 | Browser cookie expiry MUST use the absolute window and bearer authentication MUST use the access window; the constants MUST remain `DEFAULT_SESSION_ROTATION_MS = 15 min` and `DEFAULT_SESSION_ABSOLUTE_MS = 90 days`. | V02 |
| ADR-0017-C13 | The record MUST NOT claim a 30-day idle timer, OAuth/OIDC compliance or physical Android Auto/MeloAmp qualification. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- Clients keep a usable session for up to 90 days without a permanent credential.
- Rotation produces replay evidence, so reuse of a consumed credential revokes
  the whole family.
- No second credential store, token type or service is introduced.
- Browser cookie and CSRF behavior from [ADR-0015](0015-browser-session-boundary.md)
  stays intact.
- Revocation and capability changes apply to new requests immediately.

### Negative consequences and risks

- The credential is both access and refresh material, so a client must treat its
  stored value with refresh-token care.
- No separate 30-day idle timer exists; inactivity is bounded only by the access
  window plus client refresh behavior.
- Clients must implement single-flight refresh; two concurrent refreshes revoke
  the family as a deliberate fail-safe, which can look like an outage to a buggy
  client.
- An already-open ranged response is not retroactively truncated after
  revocation.
- Physical Android Auto/MeloAmp qualification remains external, and no
  OAuth/OIDC compliance is claimed.

### Compatibility and product behavior

The record changes how long a session remains usable and how it is renewed. It
preserves the browser/native response shapes and the `HttpOnly` cookie behavior
from [ADR-0015](0015-browser-session-boundary.md). Native clients that send
`{"refreshToken":"…"}` continue to receive `accessToken`. A client that refreshes
concurrently must be corrected to single-flight rather than having the server
accept both successors.

## 8. Security, privacy and data integrity

The security model is stated in the decision: 256-bit random credential with only
its digest stored, transactional rotation with one winner, replay detection by
family revocation, current account status checked on refresh, and current
capabilities and scopes re-evaluated on every request. Revocation is immediate for
new requests because state is re-read; an already-open ranged response is
explicitly not retroactively truncated, which is a recorded limitation rather than
an oversight. The credential being both access and refresh material raises the
client-side handling bar, which the record states explicitly. No OAuth/OIDC
compliance is claimed, so integrators cannot assume standard grant semantics.
Independent security review remains pending as recorded.

## 9. Performance, memory and operational implications

The design reuses the existing durable session engine, so there is no new service
to operate and no second credential store to back up. Every request re-reads
session/family state, which is the mechanism that makes revocation immediate; the
record accepts that cost. Rotation is serialized on the session row, so
concurrent refresh is safe but not parallel. No latency or throughput measurement
is recorded. The constants are fixed configuration values in
`api/src/auth/mod.rs`; changing them is a decision change, not tuning. Physical
Android Auto/MeloAmp qualification remains external.

## 10. Implementation, migration and recovery

Implementation must provide the dual-window credential, transactional rotation,
replay evidence and family revocation, account-status checking on refresh,
current capability evaluation per request, and the recorded configuration
constants. Behavior must remain compatible with the browser and native shapes in
[ADR-0015](0015-browser-session-boundary.md).

Migration from a non-rotating session model must not leave two valid credentials
for one family; a transitional client that cannot serialize refresh must be fixed
rather than accommodated by weakening replay detection. Recovery from a replay
revocation is re-authentication. This record was migrated on 2026-12-05 with its
substance unchanged; recovery of the pre-migration document is a Git operation on
the migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0017-C01 | Credential-store and dependency review | One family credential; no second store or refresh-token service | Review; planned |
| V02 | ADR-0017-C02, C12 | Advance time past `auth_session.rotate_at`; inspect browser cookie expiry and bearer acceptance | Normal and stream requests reject after 15 minutes; cookie uses the absolute window; bearer uses the access window | Planned |
| V03 | ADR-0017-C03, C04, C10 | Refresh before and after the 90-day boundary; inspect response and cookie | Rotation succeeds within the window and is atomic; the replacement is returned once; expiry is not extended | Planned |
| V04 | ADR-0017-C05, C06 | Credential inspection and concurrent refresh race | Only a digest is stored; exactly one concurrent refresh wins | Planned |
| V05 | ADR-0017-C07, C08 | Replay a consumed credential; refresh as a disabled account | Family is revoked with `ReplayDetected`; disabled account cannot refresh | Planned |
| V06 | ADR-0017-C09 | Revoke a session, then issue a new and an in-flight request | New requests are rejected immediately; an open ranged response is not truncated | Planned |
| V07 | ADR-0017-C11, C13 | Two concurrent refreshes from one client; scope review | The family fails safe by revocation; no idle-timer, OAuth/OIDC or device-qualification claim appears | Planned |

The original record states these security properties and limitations without
citing numbered validation or acceptance entries; it names the constants and the
session engine as its evidence. No check is reported as passed here, and the
independent security review remains pending as recorded.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0015](0015-browser-session-boundary.md) | Adds access/refresh windows, rotation and replay detection to the session boundary |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Browser cookie and native bearer shapes that carry the rotated credential |
| Related | [ADR-0030](0030-device-auth-and-credential-store.md) | CLI device authorization and OS credential storage handle the stored credential with refresh-token care |
| Related | [ADR-0010](0010-native-authentication.md) | Native authentication boundary and credential classes |
| Evidence | `api/src/auth/mod.rs` (`DEFAULT_SESSION_ROTATION_MS`, `DEFAULT_SESSION_ABSOLUTE_MS`) | Configuration constants named by the source record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping, pre-renumbering alias and legacy exception record |

The former duplicate identity is recorded in the numbering note at the top of this
record and in the lifecycle table: a pre-renumbering reference to API ADR 0008
about session refresh means this record, while a reference to API ADR 0008 about
statistics and reporting means [ADR-0014](0014-reporting-by-design.md).

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Filed originally as a second API "ADR 0008"; the original proposal date was not recorded |
| Not recorded | Accepted for implementation | Not preserved | Accepted for implementation with independent security review pending; the original acceptance date, approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0017 |
| Before 2026-12-05 | Renumbered to API 0011 | Not recorded | Resolved the collision with the reporting record; the exact renumbering date and authority were not recorded |
| 2026-12-05 | Migrated to global ADR-0017 | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. Independent security review remains pending as recorded. The missing
original approval provenance requires a separate owner confirmation or durable
approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted implementation
decision and its stated security properties. Outstanding items:

- Original acceptance date, approval authority and reference are not preserved
  (exception LEGACY-APPROVAL-0017).
- Independent security review remains pending.
- No 30-day idle timer is implemented; inactivity is bounded by the access window
  plus client refresh behavior.
- No OAuth/OIDC compliance is claimed.
- Physical Android Auto/MeloAmp qualification remains external.
