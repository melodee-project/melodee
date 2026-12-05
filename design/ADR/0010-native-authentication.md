---
id: ADR-0010
title: "Native authentication and separate account UI"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - auth-ui
  - cli
categories:
  - authentication
  - security
  - identity
summary: "Narrow native authentication in the API with a separate account UI, linked credentials and distinct compatibility, session and automation credentials."
date_recorded: "2026-11-28"
date_proposed: null
date_accepted: "2026-11-28"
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
refines: []
related_adrs:
  - ADR-0015
  - ADR-0017
  - ADR-0030
  - ADR-0032
legacy_ids:
  - "api/0004"
  - "design/adr/api/0004-native-authentication.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0010. Protocol and library implementation gates remain open as recorded."
---

# ADR 0010 — Native authentication and separate account UI

## 1. Context and problem statement

The user wants smooth Google sign-in, passkeys, magic links and Android biometric
convenience without a required external identity deployment or future dependence
on one identity product's licensing choices. The API must remain headless.
Existing compatibility clients impose their own login contracts.

The decision therefore has to satisfy two directions at once. Convenience
methods must work without making Melodee's access depend on a third-party
identity product. Compatibility clients (OpenSubsonic and Jellyfin) have
pre-existing authentication mechanisms that cannot be replaced by a new scheme
without breaking them. In between sits the native Melodee account: one identity
owning linked credentials, sessions and listener state.

This record is the baseline 0.1.0 direction (decision register D14 and D24) dated
2026-11-28. It is a legacy record migrated to the flat ADR repository; its
original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Smooth Google sign-in, passkeys, magic links and Android biometric convenience | Recorded context in this ADR | Multiple sign-in methods attach to one account |
| No required external identity deployment | Recorded context in this ADR | Melodee owns the authorization capability instead of delegating it |
| No future dependence on one identity product's licensing choices | Recorded context in this ADR; recorded license-review consequence | Library choice must be reviewed; the capability cannot be a thin wrapper |
| The API must remain headless | Recorded context in this ADR; [ADR-0008](0008-headless-services-and-storage-boundary.md) | Authentication lives in the API; sign-in and account management live in a separate UI |
| Existing compatibility clients impose their own login contracts | Recorded context in this ADR; [ACCEPTANCE](../../api/design/ACCEPTANCE.md) A35–A39 | OpenSubsonic and Jellyfin mechanisms must be proven early and kept distinct |
| Protected credential objects must not enter the database | Recorded consequences in this ADR; [ADR-0008](0008-headless-services-and-storage-boundary.md) | Protected object persistence honours the no-binary-database boundary |
| A Google client library alone must not be treated as authentication | Recorded consequences in this ADR | Session, replay, recovery and revocation are explicit obligations |

## 3. Alternatives considered

The original record states the decision and consequences directly; it does not
tabulate options. The alternatives below are the ones its recorded context and
decision text exclude, with dispositions attributed to the recorded decision.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Require an external identity deployment (delegate authentication to a provider) | Less authentication code to own | Contradicts the requirement; adds a deployment dependency and licensing exposure | Rejected by the recorded decision |
| Adopt one identity product and wrap its client library | Fastest path to provider sign-in | Future dependence on that product's licensing choices; a client library alone does not supply session, replay, recovery or revocation | Rejected: narrow native capability with mature protocol/cryptographic libraries |
| Reuse a provider password or passkey secret as the compatibility password | No separate compatibility credential | Couples two security domains and repurposes a secret; explicitly prohibited | Rejected |
| Build a single credential type for compatibility, session and automation use | Fewer credential concepts | Collapses distinct trust and lifetime requirements into one secret | Rejected: protocol credentials, native sessions and scoped automation credentials remain separate |
| Native authentication inside the API with a separately built auth UI and linked credentials on a stable Melodee user | Owns the capability, serves all clients, keeps the deployment self-contained | Owning authentication includes authorization-server, session, replay, recovery and revocation obligations | Selected |

## 4. Decision

The recorded decision is:

1. Implement narrow account and authentication capability in `melodee-auth`
   inside the API, using mature protocol and cryptographic libraries.
2. Keep sign-in and account management in a separate auth UI.
3. A stable Melodee user owns linked credentials and listener state.
4. Native client flows and local biometric unlock are distinct controls.
5. Prove supported OpenSubsonic and Jellyfin authentication mechanisms early.
6. Protocol credentials are explicitly separated from native sessions and
   scoped automation credentials.
7. No provider password or passkey secret is repurposed as a compatibility
   password.

Status qualification recorded in the original document: this is an Accepted
direction, while protocol and library implementation gates remain open. The
record authorizes the boundaries and credential separation, not the completion
of every mechanism.

## 5. Rationale

Recorded rationale, taken from the context: the user wants convenient
provider-backed and phishing-resistant sign-in without a required external
identity deployment or future dependence on one identity product's licensing
choices, while the API stays headless and compatibility clients keep their own
login contracts.

Inferred from the recorded decision text: owning a narrow capability in the API
keeps the deployment self-contained and lets one Melodee account own linked
credentials and listener state; separating the account UI keeps credential
handling away from administrative surfaces; and keeping protocol credentials,
native sessions and automation credentials distinct prevents one credential
domain from becoming a universal secret. Proving compatibility mechanisms early
is the only way to discover whether their login contracts can be honoured before
dependent client work is planned.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0010-C01 | Account and authentication capability MUST live in the API (`melodee-auth`) using mature protocol and cryptographic libraries; the API MUST remain headless. | V01 |
| ADR-0010-C02 | Sign-in and account management MUST be presented by a separate auth UI; the API MUST NOT embed a credential-handling browser surface. | V01 |
| ADR-0010-C03 | A stable Melodee user MUST own linked credentials and listener state; adding a sign-in method MUST NOT create a second listener identity. | V02 |
| ADR-0010-C04 | Native client flows and local biometric unlock MUST remain distinct controls. | V02 |
| ADR-0010-C05 | Supported OpenSubsonic and Jellyfin authentication mechanisms MUST be proven before dependent compatibility work is claimed. | V03 |
| ADR-0010-C06 | Protocol credentials, native sessions and scoped automation credentials MUST remain distinct credential classes. | V04 |
| ADR-0010-C07 | No provider password or passkey secret MUST be repurposed as a compatibility password. | V04 |
| ADR-0010-C08 | Protected credential objects MUST NOT be persisted as binary objects in any Melodee database. | V05 |
| ADR-0010-C09 | Owning authentication MUST include authorization-server, session, replay, recovery and revocation obligations; a provider client library alone is insufficient. | V06 |
| ADR-0010-C10 | A real-client matrix, recovery exercises and security review MUST be release gates. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- Convenience sign-in methods work without an external identity deployment.
- One stable Melodee account carries linked credentials and listener state.
- Compatibility clients keep their own authentication mechanisms instead of
  being forced onto a new scheme.
- Credential classes stay separated, so a compromise in one class does not
  automatically grant another.
- Provider licensing exposure is reviewed rather than assumed away.

### Negative consequences and risks

- Owning authentication includes authorization-server, session, replay, recovery
  and revocation obligations; a Google client library alone is insufficient.
- Protected object persistence must honour the no-binary-database boundary,
  which constrains how libraries persist state.
- License review reduces dependency risk without guaranteeing future
  maintainers' choices.
- A real-client matrix, recovery exercises and security review are release
  gates, so compatibility claims cannot be made from unit tests alone.
- Protocol and library implementation gates remain open, so this record does not
  establish production readiness.

### Compatibility and product behavior

The decision keeps OpenSubsonic and Jellyfin login contracts as first-class
compatibility requirements and keeps native sign-in separate. No existing client
is required to change its authentication mechanism by this record. The credentials
a client may present are separated by class, so a compatibility password is not a
native session and an automation credential is not an interactive login. The
session shape that serves browsers and native clients is decided in
[ADR-0015](0015-browser-session-boundary.md), and refresh behavior in
[ADR-0017](0017-session-refresh.md).

## 8. Security, privacy and data integrity

This is a security decision. Trust boundaries: the auth UI handles credentials and
bootstrap challenges; the API owns verification, session issuance, authorization
and revocation; compatibility adapters present protocol credentials to the same
API. Least privilege is expressed through separate protocol, session and
automation credential classes. Replay, recovery and revocation are explicit
obligations rather than library side effects. Protected credential objects
(including passkey material) are binary and therefore live outside the database
under [ADR-0008](0008-headless-services-and-storage-boundary.md). No provider
token becomes a Melodee credential, and no provider password or passkey secret is
reused as a compatibility password. Privacy: listener state belongs to the stable
Melodee user, not to a provider account.

## 9. Performance, memory and operational implications

No performance target is recorded in the original record. Operationally, owning
authentication adds availability responsibility: sign-in, refresh, revocation and
recovery must work without a third-party identity service, and a provider outage
can degrade one method without disabling password or passkey sign-in. Library
choice affects binary size, update cadence and security patch latency, which is
why license and maintenance review is recorded. The real-client matrix is the
accepted way to qualify behavior on actual clients; it is a release gate, not a
performance benchmark.

## 10. Implementation, migration and recovery

The detailed contract is
[api/design/architecture/06-auth-and-security.md](../../api/design/architecture/06-auth-and-security.md).
Implementation must provide the narrow capability in `melodee-auth`, the separate
auth UI, linked credentials on a stable user, distinct native and biometric
controls, proven compatibility mechanisms, separated credential classes, and
protected object persistence outside the database.

Recovery obligations are part of the decision: account recovery, credential
revocation and session revocation must be exercisable. Migration of existing
accounts and compatibility credentials must preserve their class; an imported
credential must not silently become a native session or automation credential.
This record was migrated on 2026-12-05 with its substance unchanged; recovery of
the pre-migration document is a Git operation on the migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0010-C01, C02 | Architecture and deployment review of API and auth UI builds | Authentication is API-owned; the auth UI is separately built and no credential surface is embedded in the API | Planned |
| V02 | ADR-0010-C03, C04 | Link multiple sign-in methods to one account; exercise native flow and local biometric unlock | One listener identity; biometric unlock remains a local control, not an account credential | Planned |
| V03 | ADR-0010-C05 | OpenSubsonic and Jellyfin compatibility client checks | Supported mechanisms authenticate real compatibility clients | Planned; validation V06–V07 and acceptance A35–A39 |
| V04 | ADR-0010-C06, C07 | Credential-class review and negative tests | Protocol, session and automation credentials are distinct; no provider secret is a compatibility password | Planned; acceptance A45 |
| V05 | ADR-0010-C08 | Schema and payload inspection | No protected credential object is stored as a database binary | Planned; validation V04 |
| V06 | ADR-0010-C09, C10 | Recovery exercises, replay/revocation tests and security review | Recovery and revocation work; the real-client matrix and security review are completed before release | Planned; validation V17 and V20, acceptance A52 |

The original record cites validation V06–V07, V17 and V20 and acceptance A35–A39,
A45 and A52. Protocol/library implementation gates remain open as recorded; no
check is reported as passed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0015](0015-browser-session-boundary.md) | Refines this record: browser cookie sessions and native bearer sessions issued by one engine |
| Related | [ADR-0017](0017-session-refresh.md) | Refines the session boundary: access and refresh windows, rotation and replay detection |
| Related | [ADR-0030](0030-device-auth-and-credential-store.md) | CLI device authorization and OS credential storage implement a native credential class |
| Related | [ADR-0032](0032-boundary.md) | Auth UI boundary: independent UI with API-owned identity |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects in the database, including protected credential objects |
| Requirement | [api/design/architecture/06-auth-and-security.md](../../api/design/architecture/06-auth-and-security.md) | Authentication and security contract |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V06–V07, V17 and V20 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A35–A39, A45 and A52 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Baseline 0.1.0 direction, decision register D14 and D24 |
| 2026-11-28 | Accepted (direction) | Not preserved | Accepted direction with protocol/library implementation gates open; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0010 |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The missing original approval provenance requires a separate owner
confirmation or durable approval artifact. Acceptance is not implementation
qualification: the protocol and library gates remain open.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted authentication
direction. Where implementation behavior is recorded, it is documented in
[ADR-0015](0015-browser-session-boundary.md) and
[ADR-0017](0017-session-refresh.md). Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0010).
- Protocol and library implementation gates remain open.
- The real-client matrix, recovery exercises and security review required as
  release gates have no recorded execution evidence here.
- License and dependency review reduces risk but cannot guarantee future
  maintainers' choices.
