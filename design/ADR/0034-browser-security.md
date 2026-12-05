---
id: ADR-0034
title: "Deliberate email confirmation and reviewed device consent"
status: Accepted
record_kind: decision
scope: component
components:
  - auth-ui
categories:
  - auth-ui
  - security
  - consent
  - browser
summary: "Magic links require deliberate confirmation, device consent binds to the exact reviewed request, and the API remains authoritative for session and authorization checks."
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
  - ADR-0017
related_adrs:
  - ADR-0015
  - ADR-0017
  - ADR-0036
legacy_ids:
  - auth-ui/0003
  - design/adr/auth-ui/0003-browser-security.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0034. Historical status is preserved."
---

# ADR 0034 — Deliberate email confirmation and reviewed device consent

## 1. Context and problem statement

The Auth UI handles two consequential one-time interactions in the browser:
signing in from an emailed magic link, and approving a device-authorization
consent request. Both are vulnerable to browser behavior that the user did not
intend. Link scanners, mail clients and browser prefetching may open a magic link
before the listener does; a listener may edit a consent request after reviewing
it; and asynchronous lookups may return a stale request after the visible context
has changed.

The legacy record records an accepted implementation for API `1.0.0` and states
that upstream security invariants remain authoritative. The decision separates
presentation behavior in the Auth UI from enforcement in the API: the UI must not
consume a link or approve a grant merely because a page loaded, must not become a
credential store, and must not treat a failed logout or decision request as
success.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Opening a magic link never consumes it; deliberate confirmation triggers the one-time operation | Legacy record, `design/adr/auth-ui/0003-browser-security.md` | Requires an explicit confirmation step before the API consumes the link |
| Remove the sensitive URL promptly; hold only ephemeral memory as necessary; no persistent browser bearer | Legacy record | Prevents token leakage and persistent client-side credential storage |
| API HttpOnly session, CSRF and origin checks are authoritative | Legacy record; [ADR-0015](0015-browser-session-boundary.md) | The UI cannot substitute its own session or origin enforcement |
| Device consent binds to the exact reviewed code/account/client/scopes/expiry | Legacy record | Consent is tied to a specific reviewed request, not to a generic approval |
| Reset consent on any change; reject stale asynchronous responses; no automatic approval | Legacy record | Prevents approval of a request the listener did not review |
| The server enforces grant identity, recency, expiry and atomic consumption | Legacy record; [ADR-0017](0017-session-refresh.md) | The UI cannot fix an upstream authorization race |
| Logout and decision network errors are not success | Legacy record | Error handling must report failure honestly |
| An extra click and re-review protect accidental or mismatched approval | Legacy record | The usability cost is consciously accepted |
| Test scanner-like loading, editing after consent, racing lookups and explicit denial | Legacy record | Defines the required browser test scenarios |
| No analytics or external content in auth routes | Legacy record | Limits third-party data exposure and request side effects |

## 3. Alternatives considered

The legacy record states the chosen behavior and its trade-off but does not
tabulate alternatives. The following comparison is reconstructed from the recorded
prohibitions; it does not attribute additional owner rationale.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Require deliberate confirmation, then let the API perform the one-time operation | Scanner-safe; user intent is explicit; the UI remains a thin client | One extra click; a confirmation screen must be maintained | Selected; recorded as accepted implementation |
| Consume the magic link when the URL is opened or prefetched | Fewer steps; no confirmation screen | A scanner, mail preview or prefetch could consume the one-time link before the listener acts | Rejected by the recorded requirement that opening never consumes |
| Persist a bearer or token in browser storage for convenience | Survives reloads and simplifies retries | Creates a persistent browser bearer; conflicts with the authoritative HttpOnly session boundary | Rejected by the recorded no-persistent-bearer constraint |
| Auto-approve or pre-check device consent when the page loads | Fastest consent flow | Approves a request the listener may not have reviewed; mismatched or accidental approval | Rejected by the recorded no-automatic-approval requirement |
| Validate consent only in the browser | Simple client-side logic | The UI cannot enforce grant identity, recency, expiry or atomic consumption, and cannot fix an upstream race | Rejected; server enforcement is required |
| Treat a failed logout or decision network call as success | Cleaner-looking UI state | Misreports the security outcome and leaves the user with a false belief | Rejected by the recorded error-handling rule |

## 4. Decision

The accepted implementation for API `1.0.0`, preserved from the legacy record, is
that:

1. Opening a magic link never consumes it. Deliberate confirmation triggers the
   one-time operation.
2. The sensitive URL is removed promptly; the UI holds only ephemeral memory as
   necessary and never keeps a persistent browser bearer.
3. The API's HttpOnly session, CSRF checks and origin checks are authoritative.
4. Device consent binds to the exact reviewed code, account, client, scopes and
   expiry. It resets on any change, stale asynchronous responses are rejected and
   nothing is approved automatically.
5. The server enforces grant identity, recency, expiry and atomic consumption; the
   UI cannot fix an upstream authorization race.
6. A logout or decision network error is not success and must not be reported as
   one.
7. The extra click and re-review are accepted as the cost of protecting against
   accidental or mismatched approval.
8. Scanner-like loading, editing after consent, racing lookups and explicit denial
   are the required test scenarios.
9. Auth routes contain no analytics and no external content.

The decision governs browser behavior and the division of enforcement between UI
and API. It does not redefine the session mechanics of
[ADR-0015](0015-browser-session-boundary.md) or the session-refresh behavior of
[ADR-0017](0017-session-refresh.md).

## 5. Rationale

The trade-off is explicit in the legacy record: an extra click and re-review are
accepted to protect accidental or mismatched approval.
Inferred from the recorded decision text: a deliberate confirmation step makes a
one-time link safe against scanners and prefetch because page load alone cannot
spend it. Promptly removing
the sensitive URL and avoiding a persistent browser bearer reduce the window and
the places in which a credential can leak. Binding consent to the exact reviewed
context and resetting on change ensures the listener approves what they actually
saw. Server-side enforcement of grant identity, recency, expiry and atomic
consumption is necessary because the browser cannot arbitrate a race or prevent a
replayed or stale request. Reporting errors as success would misstate the security
outcome. The absence of analytics and external content in auth routes removes
third-party requests and data flows from the most sensitive screens.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0034-C01 | Opening a magic link MUST NOT consume it; only deliberate confirmation may trigger the one-time operation. | V01 |
| ADR-0034-C02 | The sensitive URL MUST be removed promptly, and the UI MUST hold only ephemeral memory as necessary and MUST NOT keep a persistent browser bearer. | V02 |
| ADR-0034-C03 | The API's HttpOnly session, CSRF checks and origin checks MUST remain authoritative; the UI MUST NOT create a substitute session or skip these checks. | V03 |
| ADR-0034-C04 | Device consent MUST bind to the exact reviewed code, account, client, scopes and expiry, and MUST reset on any change. | V04 |
| ADR-0034-C05 | Stale asynchronous responses MUST be rejected and nothing may be approved automatically. | V04 |
| ADR-0034-C06 | The server MUST enforce grant identity, recency, expiry and atomic consumption; the UI MUST NOT attempt to compensate for an upstream authorization race. | V05 |
| ADR-0034-C07 | A logout or decision network error MUST be treated as failure and MUST NOT be reported as success. | V06 |
| ADR-0034-C08 | Auth routes MUST NOT include analytics or external content. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- A magic link cannot be spent by a scanner, mail preview or prefetch.
- The listener reviews the actual consent context before approval, reducing
  accidental or mismatched grants.
- Sensitive URL material is short-lived and no persistent browser bearer exists.
- Authorization decisions remain server-authoritative and resistant to client
  tampering.
- Failure reporting is honest, so a failed logout or decision is not mistaken for
  success.
- Auth routes carry no analytics or external content.

### Negative consequences and risks

- The listener pays an extra click and, on change, a re-review.
- Consent reset behavior adds UI state complexity and requires careful handling of
  asynchronous responses.
- The UI cannot repair an upstream authorization race; correctness depends on the
  API enforcing identity, recency, expiry and atomic consumption.
- Prompt URL removal and ephemeral handling must be implemented deliberately, and
  a regression could leak the link in history or logs.

### Compatibility and product behavior

This decision changes the sign-in and consent interaction semantics: a magic link
lands on a confirmation step rather than completing sign-in on load, and a changed
consent request must be re-reviewed. Existing API session behavior is unchanged
and remains governed by [ADR-0015](0015-browser-session-boundary.md). No API
contract or stored-data migration is implied by this record.

## 8. Security, privacy and data integrity

The browser is an untrusted environment, so the decision treats every UI-side
check as presentation rather than enforcement. Magic-link and consent tokens are
sensitive URL material: prompt removal, ephemeral memory and no persistent
bearer limit their exposure through browser history, storage and logs. The API's
HttpOnly session, CSRF and origin checks remain the authority, which prevents the
UI from weakening them. Consent is bound to the exact reviewed code, account,
client, scopes and expiry and resets on any change, so a stale or altered request
cannot inherit an earlier approval; stale asynchronous responses are discarded and
nothing is auto-approved. Grant identity, recency, expiry and atomic consumption
are server-enforced because a browser cannot prevent a race or replay. Treating
logout and decision network errors as failures keeps the reported state aligned
with the actual security outcome. Excluding analytics and external content from
auth routes removes third-party data collection and third-party request paths from
credential-handling screens.

## 9. Performance, memory and operational implications

The decision favors short-lived, minimal state: only ephemeral memory is retained
for sensitive URL material, and no persistent browser bearer is stored. That
reduces browser storage use at the cost of requiring re-entry or re-confirmation
after a reload. Excluding analytics and external content removes third-party
requests from auth routes, which also removes their latency and failure modes.
The legacy record states no latency, throughput or resource target and preserves
no measurement; any performance claim would require separate evidence.

## 10. Implementation, migration and recovery

The Auth UI must implement a magic-link landing surface that does not consume the
link on load, an explicit confirmation action that triggers the API's one-time
operation, and prompt removal of the sensitive URL. It must implement a device
consent surface that renders the exact pending request, resets consent when the
reviewed context changes, discards stale asynchronous results and requires an
explicit approval. API interactions must use the HttpOnly cookie session and let
the API enforce CSRF, origin, grant identity, recency, expiry and atomic
consumption. Logout and decision failures must surface as failures. The required
browser scenarios are scanner-like loading, editing after consent, racing lookups
and explicit denial. No data migration is required. Recovery is a Git revert to
the prior frontend revision; the API's one-time-operation semantics remain the
durable guarantee.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0034-C01 | Browser test: load a magic link without confirming, including a scanner-like or prefetch-style load, then confirm deliberately | The link remains unconsumed on load and is consumed only after confirmation | Planned — test scenario recorded; no executed evidence preserved |
| V02 | ADR-0034-C02 | Inspect browser history, storage and runtime behavior after link handling | The sensitive URL is removed promptly, only ephemeral memory is used and no persistent bearer exists | Planned — no executed evidence preserved |
| V03 | ADR-0034-C03 | Review API/session integration and attempt to use the UI without the API-issued HttpOnly session, CSRF token and valid origin | API checks remain authoritative and cannot be bypassed from the UI | Planned — no executed evidence preserved |
| V04 | ADR-0034-C04, C05 | Browser test: edit the consent request after review; resolve a lookup after the context changes; attempt automatic approval | Consent resets on change, stale responses are rejected and nothing is auto-approved | Planned — test scenario recorded; no executed evidence preserved |
| V05 | ADR-0034-C06 | Review server-side grant identity, recency, expiry and atomic-consumption enforcement; attempt a raced or reused grant | The server rejects stale or replayed grants atomically | Planned — depends on API enforcement |
| V06 | ADR-0034-C07 | Simulate logout and decision network failures | The UI reports failure and does not present success | Planned — no executed evidence preserved |
| V07 | ADR-0034-C08 | Inspect auth routes for analytics scripts and external content | No analytics or external content is loaded | Planned — no executed evidence preserved |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0015](0015-browser-session-boundary.md) | Adds component-level browser interaction rules on top of the authoritative cookie-session boundary without overriding it |
| Refines | [ADR-0017](0017-session-refresh.md) | Adds browser-facing consent and error-handling detail that must remain consistent with session refresh behavior |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Defines the HttpOnly session, CSRF and origin enforcement that this record relies on |
| Related | [ADR-0017](0017-session-refresh.md) | Session refresh constrains how the UI may recover after a stale or failed browser interaction |
| Related | [ADR-0036](0036-passkey-browser-boundary.md) | The passkey browser boundary applies the same server-authoritative pattern for WebAuthn and recent-authentication step-up; consent and step-up must not auto-approve |
| Related requirement | Required browser scenarios recorded in `design/adr/auth-ui/0003-browser-security.md` | Scanner-like loading, editing after consent, racing lookups and explicit denial |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Unknown (pre-migration) | Accepted implementation for API `1.0.0` (legacy state) | Not preserved | The legacy record states an accepted implementation; it does not record the original approval date, decision authority or approval reference. The status is preserved as Accepted without reapproval. |
| 2026-12-05 | Recorded and migrated into the flat ADR repository | Owner instruction for the architectural governance remediation, 2026-12-05 | `date_recorded`; recorded in `design/evidence/adr-migration/OWNER-DECISION.md`; approval gap tracked as exception LEGACY-APPROVAL-0034. No acceptance date or decision authority is inferred. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a migrated legacy decision whose
substance and historical status are preserved. Outstanding items are the missing
original approval provenance (exception LEGACY-APPROVAL-0034), execution evidence
for the required browser scenarios, and confirmation that the API enforces grant
identity, recency, expiry and atomic consumption. The legacy record explicitly
states that the UI cannot fix an upstream authorization race; that server-side
guarantee remains outside this record and must be verified in the API.
