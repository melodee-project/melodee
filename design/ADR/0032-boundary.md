---
id: ADR-0032
title: "Independent UI, API-owned identity"
status: Accepted
record_kind: decision
scope: component
components:
  - auth-ui
categories:
  - auth-ui
  - authentication
  - boundaries
  - ui
summary: "The Auth UI is a separate React application with no database or credential-verification service; the API owns identity, policy and contracts."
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
legacy_ids:
  - auth-ui/0001
  - design/adr/auth-ui/0001-boundary.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0032. Historical status is preserved."
---

# ADR 0032 — Independent UI, API-owned identity

## 1. Context and problem statement

The product has a headless API, an Admin UI and a separate Auth UI. The legacy
record describes this decision as an **inherited accepted direction** from
upstream ADR 0004 and decisions D14/D24, and restates the resulting boundary for
the Auth UI rather than re-deciding it locally.

The browser application must present sign-in, recovery and account operations
without becoming a second identity authority. The API already contains the
identity implementation in the `melodee-auth` Rust crate. If the browser UI were
allowed its own database, credential-verification service or identity proxy, the
product would gain competing authentication logic, a second credential store and
a second deployment dependency. The record therefore fixes where identity,
policy and contract authority live, and what the UI is permitted to present.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Keep the existing React proof of concept and the independent application/repository boundary | Legacy record, `design/adr/auth-ui/0001-boundary.md` | Rejects a rewrite into the API or merge into the Admin UI |
| `melodee-auth` remains a Rust crate within the headless API | Legacy record | Credential verification and identity stay server-side |
| The browser UI has no database and no credential-verification service | Legacy record; [ADR-0010](0010-native-authentication.md) | The UI must be an API consumer only |
| Listener identity survives provider and credential changes | Legacy record; [ADR-0010](0010-native-authentication.md) | Identity is attached to the listener, not to a provider or credential |
| The UI presents only operations supported by server policy and contract | Legacy record; [ADR-0015](0015-browser-session-boundary.md) | Feature availability is contract- and policy-driven, not UI-invented |
| The same product serves ordinary listeners and administrators, and the Admin UI is not required for authentication | Legacy record | Auth UI must be complete for both audiences on its own |
| No binary objects in databases, including credential objects | Legacy record | Credential material must not become database blobs |
| No new mandatory identity service | Legacy record | Deployment topology must not gain an identity dependency |
| Upstream API changes are coordinated through explicit contracts rather than duplicated behavior | Legacy record; [ADR-0015](0015-browser-session-boundary.md) | The UI accepts a possible upstream feature block instead of forking server logic |

## 3. Alternatives considered

The legacy record does not enumerate considered alternatives. The following
comparison is reconstructed from the prohibitions and the stated trade-off; it
does not attribute additional rationale to the owner.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the existing React UI as an API consumer with API-owned identity | Reuses working code; one identity authority; no new service | Upstream API changes may block UI features until contracts are coordinated | Selected; the recorded accepted direction |
| Fold authentication screens into the headless API or a server-rendered surface | One deployable for authentication | Blurs the API boundary and discards the working browser application | Not selected; contradicts the separate-UI direction |
| Give the browser UI its own database or credential-verification service | Local control over identity data | Duplicated verification logic, second credential store, inconsistent policy and a wider trust boundary | Rejected by the recorded prohibitions |
| Introduce a mandatory external identity proxy or service | Delegates identity to a specialized component | Adds a mandatory dependency, deployment complexity and a new authority | Rejected by the recorded prohibition on a new mandatory identity service |
| Allow identity to change with the provider or credential | Simpler provider integration | Listener identity would not survive provider/credential changes | Rejected by the recorded identity-durability requirement |

## 4. Decision

The accepted direction, preserved from the legacy record, is that:

1. The existing React proof of concept and independent application/repository
   boundary are retained.
2. `melodee-auth` remains a Rust crate inside the headless API. The browser UI
   has no database and no credential-verification service.
3. Listener identity survives provider and credential changes.
4. The UI presents only operations that server policy and the API contract
   support.
5. The same product covers ordinary listeners and administrators, and the Admin
   UI is not required for authentication.
6. No binary objects, including credential objects, are stored in databases.
7. No new mandatory identity service is introduced.
8. Because upstream API changes may block UI features, the two components
   coordinate explicit contracts rather than duplicating server behavior.

The decision fixes the application and trust boundary. It does not decide the
specific screens, the frontend build and delivery mechanics (recorded in
[ADR-0033](0033-web-stack.md)), the browser session mechanics (recorded in
[ADR-0015](0015-browser-session-boundary.md)) or the authentication protocol
itself (recorded in [ADR-0010](0010-native-authentication.md)).

## 5. Rationale

The legacy record presents this as inherited accepted direction and gives one
explicit trade-off, not a local justification.
Inferred from the recorded decision text: a single identity authority prevents
the browser and API from diverging on credential verification, session policy and
authorization, and it keeps the UI replaceable without migrating credentials. Identity that is attached
to the listener rather than to a provider or credential avoids account churn when
a listener changes sign-in method. Restricting the UI to contract-supported
operations prevents it from inventing routes or granting capabilities the server
does not enforce. Keeping credential objects out of databases and refusing a new
mandatory identity service preserves the existing storage and deployment
boundaries.

The accepted cost is explicit: an upstream API change can block a UI feature,
and the response must be contract coordination rather than duplicated behavior.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0032-C01 | The Auth UI MUST remain a separate React application consuming the API, and MUST NOT contain a database or a credential-verification service. | V01 |
| ADR-0032-C02 | Identity and credential verification MUST be owned by the API's `melodee-auth` implementation; the UI MUST NOT reimplement them. | V02 |
| ADR-0032-C03 | Listener identity MUST be modeled so that it survives provider and credential changes. | V03 |
| ADR-0032-C04 | The UI MUST present only operations supported by server policy and the published API contract. | V04 |
| ADR-0032-C05 | The same product MUST serve ordinary listeners and administrators, and authentication MUST NOT require the Admin UI. | V05 |
| ADR-0032-C06 | No binary objects, including credential objects, may be stored in databases, and no new mandatory identity service may be introduced. | V06 |
| ADR-0032-C07 | Upstream API changes MUST be coordinated through explicit contracts; the UI MUST NOT duplicate server behavior to unblock itself. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- The browser UI reuses the working React application instead of a rewrite.
- One component owns credential verification, session issuance and authorization
  policy, so there is no second credential store to secure or migrate.
- Listener accounts remain stable when a provider or credential changes.
- Contract-driven presentation keeps UI capabilities aligned with server policy.
- Database and deployment topology stay free of credential blobs and a new
  mandatory identity service.

### Negative consequences and risks

- An upstream API change can block a UI feature until a contract update is
  coordinated; this is the trade-off the legacy record explicitly accepts.
- The Auth UI cannot locally patch around a missing or delayed API capability
  without violating the boundary.
- Identity durability depends on the API's identity model being provider-neutral;
  the UI cannot enforce that property on its own.

### Compatibility and product behavior

The decision is a boundary decision and does not itself change the API contract;
it constrains how the existing contract may be consumed. The same product serves
both listeners and administrators. The legacy text's "independent repository"
wording predates the single-repository consolidation in
[ADR-0003](0003-single-repository-consolidation.md); the binding intent preserved
here is the independent browser application and API-owned identity, not a separate
source repository.

## 8. Security, privacy and data integrity

The decision places the security boundary at the API. The browser is treated as
an untrusted client: it cannot verify credentials, issue sessions or decide
authorization, and the API enforces all of these. Because the UI has no database
and no credential store, compromise of the UI bundle cannot expose stored
credentials or identity records directly. Prohibiting binary objects, including
credential objects, in databases prevents credential material from being copied
into an inappropriate persistence layer. Refusing a new mandatory identity service
keeps the existing trust and deployment boundaries rather than adding another
party that would need equivalent security review.

## 9. Performance, memory and operational implications

The legacy record states no performance targets and preserves no measurement.
Architecturally, the UI adds no server-side persistence or verification load of its
own because every authentication operation is an API call; user-visible latency is
therefore dominated by the API and network rather than by local verification.
Operations that are not supported by server policy or contract are not offered, so
the UI does not generate speculative or unsupported request traffic. Any capacity
or latency claim for the Auth UI depends on the API and is not established by this
record.

## 10. Implementation, migration and recovery

The implementation keeps the React browser application and consumes the API's
authentication operations; the `melodee-auth` crate remains inside the headless
API. The UI must be checked against the published contract before exposing an
operation, and an unsupported operation must remain unavailable rather than being
implemented locally. There is no data migration associated with this decision: no
credential data moves into or out of the browser UI. The migration into the flat
ADR repository renumbered the record from `auth-ui/0001` to `ADR-0032` and
preserved its legacy status; recovery of the pre-migration record is a Git
operation on the migration commit. Conformance is not complete until the
constraints below are verified against a real deployment.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0032-C01 | Review the Auth UI dependency manifest, build output and server configuration; assert that no database driver, database connection or credential-verification service is present | The UI is a static/React client only, with no database or verification service | Recorded — implementation is described; no executed evidence preserved by the legacy record |
| V02 | ADR-0032-C02 | Trace each authentication operation from the UI to the API; confirm `melodee-auth` performs verification and the UI does not | No credential verification or identity issuance occurs in the UI | Recorded — no executed evidence preserved |
| V03 | ADR-0032-C03 | Review the API identity model and exercise a provider/credential change against the same listener account | The listener identity is unchanged after the provider or credential change | Recorded — no executed evidence preserved |
| V04 | ADR-0032-C04 | Contract test or route review: enumerate UI operations and compare them with the published API contract and server policy | The UI exposes no operation absent from the contract/policy | Recorded — no executed evidence preserved |
| V05 | ADR-0032-C05 | Exercise listener and administrator authentication without the Admin UI deployed | Both audiences complete authentication using the Auth UI alone | Recorded — no executed evidence preserved |
| V06 | ADR-0032-C06 | Schema and dependency review: confirm no binary/credential columns and no new mandatory identity service in the deployment topology | No credential blobs in databases; no added identity service | Recorded — no executed evidence preserved |
| V07 | ADR-0032-C07 | Review change history for UI-side duplication of API behavior and confirm upstream coordination records | Blocked features are resolved by contract change, not duplicated server logic | Recorded — no executed evidence preserved |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0010](0010-native-authentication.md) | The Auth UI records the component-level UI consequence of API-owned native authentication without overriding it |
| Refines | [ADR-0015](0015-browser-session-boundary.md) | The UI consumes the browser cookie-session boundary rather than owning identity or verification |
| Related | [ADR-0010](0010-native-authentication.md) | Defines the native authentication and separate account-UI direction this record depends on |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Defines the browser session boundary that constrains how the UI may authenticate |
| Historical reference | Upstream ADR 0004 and decisions D14/D24 (legacy identifiers; no individual canonical file linked) | The legacy record describes this decision as inherited from these upstream decisions; the migration metadata records the canonical refinement relationships above |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Unknown (pre-migration) | Accepted (legacy state) | Not preserved | The legacy record states "inherited accepted direction"; it does not record the original approval date, decision authority or approval reference. The status is preserved as Accepted without reapproval. |
| 2026-12-05 | Recorded and migrated into the flat ADR repository | Owner instruction for the architectural governance remediation, 2026-12-05 | `date_recorded`; recorded in `design/evidence/adr-migration/OWNER-DECISION.md`; approval gap tracked as exception LEGACY-APPROVAL-0032. No acceptance date or decision authority is inferred. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a migrated legacy decision whose
substance and historical status are preserved. The unresolved items are the
missing original approval provenance (tracked as LEGACY-APPROVAL-0032) and the
absence of preserved execution evidence for the verification table. The legacy
text's reference to an "independent repository" predates the single-repository
consolidation recorded in [ADR-0003](0003-single-repository-consolidation.md); the
application boundary remains as decided, but the source-repository wording should
not be read as a separate repository requirement today.
