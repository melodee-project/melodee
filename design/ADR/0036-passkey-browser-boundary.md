---
id: ADR-0036
title: "Passkey browser boundary"
status: Accepted
record_kind: decision
scope: component
components:
  - auth-ui
categories:
  - auth-ui
  - authentication
  - passkeys
  - security
summary: "Passkey presentation, WebAuthn calls and base64url conversion live in the Auth UI, while challenges, origin checks, protected objects and session issuance stay in the API."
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
  - ADR-0010
  - ADR-0015
related_adrs:
  - ADR-0010
  - ADR-0015
  - ADR-0034
legacy_ids:
  - auth-ui/0005
  - design/adr/auth-ui/0005-passkey-browser-boundary.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0036. Historical status is preserved; physical/synced authenticator and protected-object recovery qualification remains external."
---

# ADR 0036 — Passkey browser boundary

## 1. Context and problem statement

API `1.0.0` implements a cookie-only browser boundary for passkeys. The legacy
record describes an accepted local implementation consequence of upstream ADR
0004/0009 for that API version, and states that it supersedes the development-era
blocked-sign-in decision.

The API surface at issue is specific:

- `POST /api/v1/auth/passkeys/sign-in/finish` sets HttpOnly session and CSRF
  cookies for browser requests and returns no reusable bearer.
- The passkey list publishes labels, creation/last-used timestamps, counter,
  transports and backup state, without protected-object or raw credential IDs.
- `PUT /api/v1/auth/passkeys/{id}` edits a label.
- `POST /api/v1/auth/passkeys/step-up/start|finish` provides a genuine
  recent-authentication step-up and refreshes session freshness.
- Capability discovery reports WebAuthn relying-party (RP) configuration and
  whether protected storage is writable.
- The one-time sign-in flow cookie is cleared after use.

The browser must present and drive WebAuthn without becoming a verifier or a
second credential store. It must not expose protected objects, raw credential
IDs, user handles or challenge bytes, must not silently bypass the API's
last-usable-path guard, must handle a recent-authentication step-up explicitly,
and must describe virtual-authenticator verification honestly rather than as
physical-authenticator qualification.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The Auth UI presents WebAuthn and performs native calls and base64url conversion only | Legacy record, `design/adr/auth-ui/0005-passkey-browser-boundary.md` | Verification logic and protected state remain server-side |
| All challenges, origin/RP checks, signatures, counters, protected-object storage and session issuance stay in `melodee-api` | Legacy record; [ADR-0010](0010-native-authentication.md) | The browser cannot approve or verify a passkey on its own |
| Discoverable passkey sign-in receives only HttpOnly cookies and no reusable bearer | Legacy record; [ADR-0015](0015-browser-session-boundary.md) | The UI never reads or persists a bearer |
| Enrollment, listing, label editing, revocation and step-up use the interactive cookie session and recent-auth policy | Legacy record; [ADR-0015](0015-browser-session-boundary.md) | Success is shown only after API confirmation |
| A `403 reauthentication_required` opens an explicit step-up dialog | Legacy record | Recent-auth recovery is a user-visible decision, not an automatic retry |
| The UI does not render protected-object IDs, raw credential IDs, user handles or challenge bytes | Legacy record | Metadata exposure is deliberately limited |
| Enrollment is disabled with an operator-prerequisite message when `protectedStorageWritable` is false, while existing passkeys may still sign in | Legacy record | Honest degraded-state behavior |
| The API's last-usable-path guard is surfaced, never bypassed | Legacy record | Prevents the UI from locking a listener out |
| Virtual-authenticator verification is labeled separately from physical, synced-provider, hardware recovery and restore qualification | Legacy record | Prevents overstating qualification |
| AC-31/32/33 are implemented and live-verified with Chromium's virtual authenticator; AC-34 remains external | Legacy record | Defines what is actually verified and what remains outstanding |
| Future API changes to passkey cookies, metadata, labels or step-up must reach the contract pin, runtime validators and integration harness | Legacy record | Keeps the browser boundary synchronized with the API |

## 3. Alternatives considered

The legacy record states the API boundary and the UI decision but does not
tabulate alternatives. The following comparison is reconstructed from the recorded
prohibitions; it does not attribute additional owner rationale.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Auth UI owns presentation, native WebAuthn calls and base64url conversion; the API owns challenges, verification, protected objects and session issuance | Browser-native WebAuthn with a single server-side authority; no bearer in the client | The UI must faithfully map API metadata and surface step-up and degraded states | Selected; recorded as accepted local implementation |
| Verify assertions or manage protected objects in the browser | Fewer API round trips | The browser would become the verifier and credential store; counters, origin/RP checks and protected objects would be exposed | Rejected by the recorded boundary |
| Store a reusable bearer in browser storage after passkey sign-in | Simpler subsequent calls | Conflicts with the cookie-only boundary and creates a persistent browser credential | Rejected by the no-reusable-bearer requirement |
| Automatically retry with a silent step-up when a request returns `403 reauthentication_required` | Fewer prompts | Hides a recent-authentication requirement; nothing may be auto-approved | Rejected by the explicit step-up dialog requirement |
| Render full credential metadata, including protected objects and raw IDs | Easier debugging and richer display | Exposes protected-object identifiers, raw credential IDs, user handles and challenge bytes | Rejected by the metadata constraint |
| Treat Chromium virtual-authenticator verification as physical-authenticator qualification | One test run appears to cover all cases | Overstates qualification and omits hardware, synced-provider and recovery behavior | Rejected by the separate-labeling requirement |

## 4. Decision

The accepted local implementation for API `1.0.0`, preserved from the legacy
record, is that:

1. The Auth UI owns presentation, native WebAuthn calls and base64url conversion
   only. All challenges, origin/RP checks, signatures, counters, protected-object
   storage and session issuance remain in `melodee-api`.
2. Discoverable passkey sign-in is implemented and receives only HttpOnly
   cookies. The UI never reads or persists a bearer.
3. Enrollment, listing, label editing, revocation and step-up use the interactive
   cookie session and the API's recent-auth policy. Success is shown only after API
   confirmation.
4. A `403 reauthentication_required` opens an explicit step-up dialog. A passkey
   assertion refreshes the current session; email reauthentication remains the
   fallback. Nothing is auto-approved.
5. The UI does not render protected-object IDs, raw credential IDs, user handles
   or challenge bytes. It does not invent labels or timestamps.
6. When `protectedStorageWritable` is false, enrollment is disabled with an
   operator-prerequisite message. Existing passkeys may still sign in.
7. The API's last-usable-path guard is surfaced, never bypassed.
8. Virtual-authenticator verification is labeled separately from physical,
   synced-provider, hardware recovery and restore qualification.

The record also states that it supersedes the development-era blocked-sign-in
decision. That predecessor is not a preserved ADR file and has no canonical ADR
identity, so no ADR link is created for it and the relationship arrays remain as
recorded. The supersession fact is preserved here.

## 5. Rationale

The legacy record does not provide a separate rationale paragraph.
Inferred from the recorded decision text: keeping challenges, origin/RP checks,
signatures, counters, protected-object storage and session issuance in
`melodee-api` preserves
a single verification authority and prevents the browser from becoming a
credential store. Cookie-only sign-in avoids a reusable bearer in browser storage
and matches the accepted session boundary. Binding every authenticated operation
to the interactive cookie session and recent-auth policy prevents a long-lived
session from silently performing sensitive passkey management. An explicit step-up
dialog preserves the meaning of recent authentication, while email fallback keeps
a recovery path. Limiting rendered metadata protects protected-object identifiers,
raw credential IDs, user handles and challenge bytes. Surfacing the last-usable-path
guard preserves the listener's ability to sign in. Separating virtual-authenticator
results from physical, synced-provider and recovery qualification keeps the
verification claim truthful.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0036-C01 | The Auth UI MUST own only presentation, native WebAuthn calls and base64url conversion; challenges, origin/RP checks, signatures, counters, protected-object storage and session issuance MUST remain in `melodee-api`. | V01 |
| ADR-0036-C02 | Discoverable passkey sign-in MUST receive only HttpOnly cookies, and the UI MUST NOT read or persist a bearer. | V02 |
| ADR-0036-C03 | Enrollment, listing, label editing, revocation and step-up MUST use the interactive cookie session and the API's recent-auth policy, and success MUST be shown only after API confirmation. | V02 |
| ADR-0036-C04 | A `403 reauthentication_required` MUST open an explicit step-up dialog; a passkey assertion MAY refresh the current session and email reauthentication MUST remain the fallback; nothing may be auto-approved. | V03 |
| ADR-0036-C05 | The UI MUST NOT render protected-object IDs, raw credential IDs, user handles or challenge bytes, and MUST NOT invent labels or timestamps. | V04 |
| ADR-0036-C06 | When `protectedStorageWritable` is false, enrollment MUST be disabled with an operator-prerequisite message while existing passkeys remain able to sign in. | V05 |
| ADR-0036-C07 | The API's last-usable-path guard MUST be surfaced and MUST NOT be bypassed. | V06 |
| ADR-0036-C08 | Virtual-authenticator verification MUST be labeled separately from physical, synced-provider, hardware recovery and restore qualification. | V07 |
| ADR-0036-C09 | Future API changes to passkey cookies, metadata, labels or step-up MUST be reflected in the contract pin, runtime validators and integration harness. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- One server-side authority verifies assertions, counters and origin/RP
  configuration, so the browser cannot approve its own passkey.
- Cookie-only sign-in avoids a reusable bearer and keeps the browser boundary
  consistent with [ADR-0015](0015-browser-session-boundary.md).
- Explicit step-up preserves the meaning of recent authentication and keeps a
  fallback path through email.
- Protected-object and raw credential metadata are not exposed to the page.
- Degraded protected storage is visible to the operator instead of failing
  silently, while existing passkeys still work.
- Virtual-authenticator evidence is described honestly.

### Negative consequences and risks

- The UI depends on the API's metadata, capability discovery and step-up
  sequence; an API change must be propagated to the pin, validators and harness.
- AC-31/32/33 were live-verified only with Chromium's virtual authenticator;
  physical, synced-provider, hardware recovery and protected-object recovery
  (AC-34) remain an external qualification.
- The step-up and degraded-storage states add UI branches that must be tested.
- Surfacing the last-usable-path guard constrains the UI from offering a
  convenient but unsafe removal path.

### Compatibility and product behavior

The boundary is implemented against API `1.0.0` and depends on the documented
endpoints, metadata fields, capability discovery and cookie behavior. Any future
API change to passkey cookies, metadata, labels or step-up must be reflected in the
contract pin, runtime validators and integration harness. The record supersedes the
development-era blocked-sign-in decision; sign-in is now expected to work through
the passkey browser boundary rather than remain blocked. Existing passkeys continue
to sign in even when enrollment is disabled for unwritable protected storage.

## 8. Security, privacy and data integrity

The security boundary is explicit: challenges, origin/RP checks, signatures,
counters and protected-object storage remain in `melodee-api`, so the browser
cannot forge verification or bypass origin checks. Sign-in returns only HttpOnly
session and CSRF cookies, with no reusable bearer, which keeps credentials out of
script-reachable storage. The UI deliberately does not render protected-object
IDs, raw credential IDs, user handles or challenge bytes, limiting the sensitive
material exposed to the page and to any client-side compromise. It does not invent
labels or timestamps, so displayed state reflects API data. The last-usable-path
guard is surfaced rather than bypassed, protecting listeners from lockout.
Enrollment is disabled when protected storage is not writable, with an
operator-prerequisite message, instead of creating credentials that cannot be
stored safely. The record also requires that virtual-authenticator results not be
presented as physical or recovery qualification, preserving the integrity of the
security claim.

## 9. Performance, memory and operational implications

The browser performs the native WebAuthn calls and base64url conversion; challenge
generation, verification and protected-object operations occur in the API, so
latency is dominated by the API round trips and the authenticator interaction
rather than by local cryptography. The UI retains no reusable bearer and no
protected-object state, which limits browser memory and storage exposure. Capability
discovery adds a request that reveals RP configuration and protected-storage
writability, allowing the UI to disable enrollment before a doomed attempt. The
legacy record states no performance target and preserves no measurement; any
latency or capacity claim requires separate evidence. Operators must ensure
protected storage is writable and the RP configuration is correct for the deployed
origin.

## 10. Implementation, migration and recovery

Implementation uses the API's passkey endpoints for discoverable sign-in
(`POST /api/v1/auth/passkeys/sign-in/finish`), listing, label editing
(`PUT /api/v1/auth/passkeys/{id}`), step-up
(`POST /api/v1/auth/passkeys/step-up/start|finish`) and capability discovery. The
UI implements the sign-in presentation, enrollment, listing, label editing,
revocation and step-up surfaces; it must show success only after API confirmation,
open an explicit step-up dialog on `403 reauthentication_required`, fall back to
email reauthentication, surface the last-usable-path guard, and disable enrollment
with an operator-prerequisite message when `protectedStorageWritable` is false. The
one-time sign-in flow cookie is cleared after use. No data migration is required by
this record. Recovery paths are the step-up assertion, the email fallback and the
surfaced last-usable-path guard; lockout prevention depends on the API guard being
preserved. Conformance is not complete until the verification table is satisfied
and AC-34 qualification is recorded.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0036-C01 | Review the WebAuthn call sites and API boundary; confirm challenges, origin/RP checks, signatures, counters, protected-object storage and session issuance are API-side | The UI performs only presentation, native calls and base64url conversion | Recorded — implementation described; no separate review evidence preserved |
| V02 | ADR-0036-C02, C03 | Live discoverable passkey sign-in with Chromium's virtual authenticator; inspect cookies/storage and exercise enrollment, listing, label editing, revocation and step-up | Only HttpOnly cookies are returned, no bearer is read or persisted, and success follows API confirmation | Passed as recorded for AC-31/32/33 — live-verified with Chromium's virtual authenticator; the remaining flows in this row remain Recorded, not separately evidenced |
| V03 | ADR-0036-C04 | Force a `403 reauthentication_required` and inspect the step-up dialog and fallback behavior | An explicit step-up dialog appears, the assertion refreshes the session, email fallback remains available and nothing is auto-approved | Recorded — behavior specified; execution evidence not preserved |
| V04 | ADR-0036-C05 | Inspect rendered passkey metadata for protected-object IDs, raw credential IDs, user handles and challenge bytes | None of the prohibited values is rendered; labels and timestamps come from the API | Recorded — no separate execution evidence preserved |
| V05 | ADR-0036-C06 | Exercise capability discovery with `protectedStorageWritable` false | Enrollment is disabled with an operator-prerequisite message and existing passkeys still sign in | Planned — recorded behavior; execution evidence not preserved |
| V06 | ADR-0036-C07 | Attempt removal or change of the last usable passkey and observe the guard | The guard is surfaced and cannot be bypassed from the UI | Planned — recorded behavior; execution evidence not preserved |
| V07 | ADR-0036-C08 | Review verification labels and qualification records | Virtual-authenticator results are labeled separately; physical, synced-provider, hardware recovery and restore qualification (AC-34) remain external | External — AC-34 qualification remains outstanding |
| V08 | ADR-0036-C09 | Review the contract pin, runtime validators and integration harness after any passkey API change | Changes to cookies, metadata, labels or step-up are reflected in all three | Planned — standing change-control requirement |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0010](0010-native-authentication.md) | Adds the component-level browser boundary for passkeys without overriding native authentication |
| Refines | [ADR-0015](0015-browser-session-boundary.md) | Applies the cookie-session and recent-auth boundary to passkey operations |
| Related | [ADR-0010](0010-native-authentication.md) | Defines the native authentication direction the passkey browser boundary serves |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Defines the HttpOnly cookie and CSRF boundary used for passkey sign-in and step-up |
| Related | [ADR-0034](0034-browser-security.md) | Shares the server-authoritative pattern for deliberate, non-automatic approval and honest failure handling |
| Supersedes (historical predecessor) | Development-era blocked-sign-in decision (no preserved ADR file; not represented by a canonical ID or link) | The legacy state line records this supersession; the predecessor is not a preserved ADR file and is deliberately not linked |
| Evidence | API `1.0.0` passkey endpoints as listed in the legacy record | The implementation boundary is defined by those endpoints and their cookie/metadata behavior |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Unknown (development era) | Development-era blocked-sign-in decision superseded | Not preserved | The legacy state line records that this record supersedes the development-era blocked-sign-in decision; the predecessor is not a preserved ADR file, and its date, authority and reference are not recorded. No ADR link is invented. |
| Unknown (pre-migration) | Accepted local implementation consequence of upstream ADR 0004/0009 for API `1.0.0` (legacy state) | Not preserved | The legacy record states an accepted local implementation; it does not record the original approval date, decision authority or approval reference. The status is preserved as Accepted without reapproval. |
| 2026-12-05 | Recorded and migrated into the flat ADR repository | Owner instruction for the architectural governance remediation, 2026-12-05 | `date_recorded`; recorded in `design/evidence/adr-migration/OWNER-DECISION.md`; approval gap tracked as exception LEGACY-APPROVAL-0036. No acceptance date or decision authority is inferred. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a migrated legacy decision whose
substance and historical status are preserved. The recorded verification is
partial: AC-31/32/33 were live-verified with Chromium's virtual authenticator, while
AC-34 (physical and synced authenticators, and protected-object recovery) remains
an external qualification. The missing original approval provenance is tracked as
exception LEGACY-APPROVAL-0036. Standing work is to propagate any future API change
to passkey cookies, metadata, labels or step-up into the contract pin, runtime
validators and integration harness, and to keep virtual-authenticator verification
labeled separately from physical, synced-provider, hardware recovery and restore
qualification.
