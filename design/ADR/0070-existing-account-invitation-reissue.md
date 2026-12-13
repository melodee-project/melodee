---
id: ADR-0070
title: "Replacement enrollment invitation for an existing never-enrolled account"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - authentication
  - accounts
  - security
  - admin
  - contracts
summary: "An administrator can re-issue a one-time enrollment invitation for an existing account that has never enrolled a sign-in method, keeping the account, its listener state and its grants, and never for an account that already has a verified sign-in path."
date_recorded: "2026-12-12"
date_proposed: "2026-12-12"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: after an account was provisioned and its user data imported, the recipient had never signed in and the operator no longer held the original one-time token; the owner required an ability to send an invitation to an existing user instead of creating a new account."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session; the directive selects re-inviting the existing account over re-provisioning a replacement account."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0010
related_adrs:
  - ADR-0008
  - ADR-0010
  - ADR-0015
  - ADR-0016
  - ADR-0032
legacy_ids: []
qualification: "Accepted 2026-12-12. Implemented as an additive `/api/v1` operation, a store-level eligibility check, an Admin UI account-detail action and disposable-database tests. The wire addition is a MINOR contract change that has not yet been released as a new version, no browser acceptance run was performed for the new panel, and no independent review is claimed."
---

# ADR 0070 — Replacement enrollment invitation for an existing never-enrolled account

## 1. Context and problem statement

Melodee has no default account, password or public registration. An account is
created by an administrator through one-time provisioning: the API creates the
account, applies its initial capability grants and returns a single high-entropy
enrollment token whose SHA-256 digest alone is stored (`api/src/store/invitations.rs`).
The recipient redeems that token at `/auth/invite`, receives one ordinary browser
session and is then expected to enrol a durable sign-in method — a passkey or a
verified email contact (ADR-0010, ADR-0032).

The token is displayed exactly once. If the operator loses it before the
recipient redeems it — or the recipient redeems it and then loses the session
before enrolling — the account exists with imported listener state and
capability grants but has no usable sign-in path. The published surface offers no
way to recover it:

- the invitation listing never re-exposes a token and has no re-issue operation;
- cancelling a pending invitation **disables** the never-onboarded account, which
  cannot then accept anything;
- account recovery requires a verified contact, which the account does not have;
- the operator bootstrap challenge is installation-scoped and refused once the
  installation has any verified sign-in path.

The only workaround in the released build was to provision a second account and
re-import the user's state, discarding the account id, its grants and any facts
already attached to it. The owner rejected that workaround and required an
invitation for the existing user.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Send an invitation to an existing user instead of creating a new account | Owner instruction 2026-12-12 | A re-issue operation target the existing account row |
| Keep the imported listener state, account id and capability grants | Owner instruction 2026-12-12; existing provisioning model | The decision must not create, delete or re-grant anything |
| No default credential, no password, no open registration | [ADR-0010](0010-native-authentication.md) | The replacement is another one-time token, never a password |
| The API remains the authorization boundary | [ADR-0008](0008-headless-services-and-storage-boundary.md), [ADR-0015](0015-browser-session-boundary.md) | Capability gate plus recent interactive authentication on the server |
| One live enrollment secret at a time | Existing `cancel`/`consume` semantics | Re-issue supersedes a pending invitation atomically |
| An invitation must not become an administrative way into an enrolled account | Existing last-sign-in-path rules, `AlreadyEnrolled` style refusals in `api/src/auth/linking.rs`, `api/src/auth/magic_link.rs`, `api/src/http/api/passkeys.rs` | Eligibility is restricted to accounts without a verified sign-in path |
| Additive contract change only, never a redefinition of a published operation | [ADR-0016](0016-ecosystem-versioning.md); `api/docs/contract-compatibility.md` | New `POST` sub-resource operation, class MINOR |
| The Admin UI must not decide authorization | Admin UI boundary rules | The action is offered on reported state and server refusals are displayed |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Re-provision a new account and re-import the user's state | No API change | Discards the account id, its capability grants and the state already attached to it; leaves an orphan never-onboarded account; repeats import cost | Rejected by the owner and this decision |
| Allow a plain "resend" that re-reveals the existing token | Simplest conceptually | The API stores only the token digest, so no surface can reproduce it; storing the token in clear would weaken the existing design | Rejected: no cleartext secret may be stored or re-exposed |
| Cancel the pending invitation and re-enable the account | Reuses existing operations | `cancel` intentionally disables the account; the token is still gone, so re-enabling leaves a pathless account | Rejected: cancellation is a terminal lifecycle action, not a recovery |
| Re-open the operator bootstrap challenge | No new operation | Installation-scoped and already refused once a verified sign-in path exists; would grant administrator authority for a listener account | Rejected |
| Permit a re-issue for any account, including enrolled ones | Uniform operation | An administrator could mint a session for an account whose owner already controls credentials — an account-takeover primitive | Rejected on security grounds |
| Add a replacement-invitation sub-resource restricted to accounts with no verified sign-in path, keeping the account row | Keeps identity, state and grants; no stored secret; no new credential type; narrow blast radius | One new operation, one new store path and an eligibility rule to keep tested | Selected |

## 4. Decision

1. The API adds `POST /api/v1/admin/accounts/{account_id}/invitations`. It is
   additive under `/api/v1`; no published operation changes.
2. The operation creates a new one-time enrollment invitation for an **existing**
   account, copying the account's current capability grants onto the new
   invitation projection. It never creates, deletes or re-grants an account, and
   it never changes the account status.
3. Any still-pending invitation for that account is marked cancelled in the same
   transaction, so exactly one live token exists. Previously consumed, expired or
   cancelled invitations are unchanged.
4. Eligibility is evaluated by the server inside the transaction:
   - unknown account → `404`;
   - account with a verified contact, an unrevoked passkey or a linked external
     identity → `409 sign_in_path_exists`;
   - non-active account → `409 account_not_active`;
   - otherwise the token is issued and the request answers `201` with the same
     created-invitation projection used by provisioning.
5. The operation requires `admin_accounts` **and** a recent interactive
   authentication, matching the other provisioning operations, and writes an
   `account.invitation_reissue` operations-audit row naming the superseded count.
6. The Admin UI offers the action on the account-detail screen only when the
   server-reported account is active with zero verified contacts and zero
   passkeys. The UI decision is convenience, not authorization: the server
   refusal is displayed instead of being retried or hidden.
7. The token handling rules of provisioning are unchanged: returned once,
   digest-only storage, never logged, never listed, delivered out of band.

## 5. Rationale

Re-issuing the enrollment secret preserves everything the owner actually needs —
the account identity with its imported state and grants — while changing only the
thing that was lost. Restricting the operation to accounts with no verified
sign-in path keeps the invitation's meaning intact: it is a way into an account
that has never had one. Widening it to enrolled accounts would turn an
administrative convenience into a session-minting takeover primitive, which is
inconsistent with the existing last-usable-sign-in-path protections elsewhere in
the authentication code.

Superseding the previous pending invitation rather than adding a second live
token keeps the provisioning model's core invariant: one account, one live
enrollment secret, consumed exactly once. Because only the digest is stored, no
alternative can "resend" the old secret, so a replacement token is the only
honest recovery.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0070-C01 | Re-issue MUST target the existing account row; it MUST NOT create, delete, re-enable or disable an account, and MUST NOT change display name or capability grants. | V01, V02 |
| ADR-0070-C02 | Re-issue MUST supersede every still-pending invitation for the account in the same transaction, so at most one live token exists. | V03 |
| ADR-0070-C03 | Re-issue MUST be refused with `409 sign_in_path_exists` when the account has a verified contact, an unrevoked passkey or a linked external identity. | V04 |
| ADR-0070-C04 | Re-issue MUST be refused with `409 account_not_active` for a non-active account, and MUST be `404` for an unknown account. | V05 |
| ADR-0070-C05 | The operation MUST require `admin_accounts` and a recent interactive authentication, and MUST write an audit row. | V06 |
| ADR-0070-C06 | The raw token MUST be returned once and MUST never be stored, listed, logged or re-exposed by any read. | V07 |
| ADR-0070-C07 | The published operation MUST be additive under `/api/v1` with a unique `operationId` and no change to existing schemas. | V08 |
| ADR-0070-C08 | The Admin UI MUST treat the server response as authoritative and MUST NOT retry or suppress a refusal. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- A provisioned account that lost its enrollment token, or whose recipient lost
  the pre-enrollment session, is recoverable without a second account.
- Imported listener state, account id and capability grants survive the
  recovery, so downstream facts and references stay valid.
- The invitation model keeps one live secret per account and digest-only
  storage.

### Negative consequences and risks

- An administrator with `admin_accounts` plus recent authentication can issue an
  enrollment token for a never-enrolled account and thereby obtain a session for
  it. That is inherent to provisioning, and the eligibility restriction bounds it
  to accounts whose owner cannot yet sign in; the audit row records every use.
- Two operations now mint enrollment tokens (`create`, `reissue`), so the
  eligibility rule must stay tested against the sign-in-path definitions when
  contacts, passkeys or identities change.
- The account projection the Admin UI reads carries verified-contact and
  passkey counts but no linked-identity count, so an account linked only through
  a provider still looks eligible to the panel until the server refuses it. The
  panel renders a domain-specific refusal for `sign_in_path_exists` and offers a
  re-read instead of hiding the error; a future projection field could make the
  panel exact, and that field is not authorized here.

### Compatibility and product behavior

The change is additive: a new path and one new request schema
(`AdminInvitationReissueRequest`, both fields optional) plus a reused response
schema. No existing operation, field or accepted value changes. The Admin UI adds
a panel on the account-detail screen. The contract artifact is re-vendored and
the consumer artifacts regenerated. Under ADR-0016 the addition is a MINOR change;
the artifact remains the current development candidate version until the owner
prepares the next release, so it must be released as the next MINOR and must not
be published under the already-released version.

## 8. Security, privacy and data integrity

The operation is not public: it requires a browser bearer/cookie session with
`admin_accounts` and a recent interactive authentication, and it is subject to
the existing administrative re-authentication middleware. Eligibility is decided
inside the same transaction that supersedes and inserts, so a concurrent
enrollment cannot be raced into an issued token. The token is generated with the
existing `SessionToken` entropy source, and only its SHA-256 digest is stored.
No new secret storage, no cleartext token, no stored password and no
binary object in PostgreSQL (ADR-0008). Refusal messages do not disclose whether
a contact, passkey or identity exists beyond the eligibility outcome the caller
is already able to read from the account projection. The audit row records the
actor, the account, the new invitation and the superseded count.

## 9. Performance, memory and operational implications

One transaction per request with a row lock on the account, one update over its
pending invitations, one insert, and a bounded capability copy. Cost is
equivalent to provisioning and negligible for administrative use. No background
job, no cache and no new operational surface. Operators do not need new
configuration; email delivery is not involved at all, so the flow works when
SMTP is unavailable.

## 10. Implementation, migration and recovery

- `api/src/store/invitations.rs`: `ReissueError` and `reissue`, implementing the
  eligibility checks, supersession, capability copy and audit in one transaction.
- `api/src/http/api/provisioning.rs`: `reissue_invitation` handler plus
  `ReissueInvitationBody`, reusing `CreatedInvitationDto` and `require_recent`.
- `api/src/http/api/mod.rs`: mounts the sub-resource route.
- `api/openapi/v1/openapi.json`: additive path and request schema; consumer
  copies and generated artifacts regenerated with `make contracts-generate`.
- `admin-ui/src/api/endpoints.ts`: `reissueAccountInvitation`.
- `admin-ui/src/features/access/SignInInvitationPanel.tsx`: the action, refusal
  display and one-time token presentation, mounted in `AccountDetailPage.tsx`.
- No database migration: the existing `account_invitation` and
  `account_invitation_capability` tables carry a second row per account.

Recovery of an accidentally issued token is the same as provisioning: the token
cannot be revoked retroactively, so the operator supersedes it by issuing another
invitation, and can cancel and disable the account if it was issued in error.
There is no migration or rollback data work; reverting the code removes the
operation but leaves any existing invitation rows consistent.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0070-C01 | `invitation_reissue_targets_the_existing_never_enrolled_account` asserts the returned `accountId` equals the provisioned account and the listing shows the same account | Same account id, no new account row | Passed (disposable database) |
| V02 | ADR-0070-C01 | Same test asserts `displayName`, `status` and `capabilities` are unchanged after re-issue | No profile or grant drift | Passed |
| V03 | ADR-0070-C02 | Same test counts live invitation rows (exactly one) and rejects the superseded token with `401` | One live token; old token dead | Passed |
| V04 | ADR-0070-C03 | Same test inserts a verified contact, then expects `409 sign_in_path_exists` | Enrolled account refused | Passed |
| V05 | ADR-0070-C04 | Same test expects `404` for an unknown account and `409 account_not_active` for a disabled account | Refusals match the contract | Passed |
| V06 | ADR-0070-C05 | Same test asserts three authorization/audit outcomes and two audit rows for the successful issues | Audit row per success | Passed |
| V07 | ADR-0070-C06 | Same test asserts the listing never contains the replacement token | No read re-exposes a token | Passed |
| V08 | ADR-0070-C07 | `prod_administration_responses_validate_against_published_schemas` validates the `201` body against the published operation; `make contracts-check` passes | Contract parity and no drift | Passed locally |
| V09 | ADR-0070-C08 | `SignInInvitationPanel` unit tests: offered only for an eligible account, a domain-specific refusal rendered for `409 sign_in_path_exists`, token shown once | No hidden retry; refusal displayed with a re-read action | Passed (Vitest) |

Open verification gaps: no real-browser acceptance run of the new Admin UI panel,
no capstone run of the full API gate after this change at the time of writing,
and no independent review. The Vitest and disposable-database suites are unit
and API-level evidence only, not production qualification.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0010](0010-native-authentication.md) | Adds one account-lifecycle operation inside the accepted native-authentication direction; no new credential type |
| Related | [ADR-0015](0015-browser-session-boundary.md) | The redeemed invitation still yields one ordinary browser session |
| Related | [ADR-0032](0032-boundary.md) | The Auth UI remains the only credential surface; the Admin UI only displays the one-time token |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary object or cleartext secret is stored |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | The addition is a MINOR contract change and must ship as the next MINOR release |
| Requirement | `api/docs/contract-compatibility.md` | New-operation evidence requirements applied |
| Evidence | `api/tests/api_v1.rs` | `invitation_reissue_targets_the_existing_never_enrolled_account` |
| Evidence | `admin-ui/src/features/access/SignInInvitationPanel.test.tsx` | Panel eligibility, refusal and one-time presentation |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-12 | Proposed | Coding agent, from the owner's instruction | The owner reported a provisioned user who had never signed in and whose original token was lost, and required an invitation for the existing account |
| 2026-12-12 | Accepted | Project owner | The direct instruction selects re-inviting the existing account over re-provisioning; this record captures the precise decision it authorizes |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Unresolved items: the owner has not yet
prepared the MINOR release that carries the new operation, the Admin UI panel has
no real-browser acceptance evidence, an operator-facing description in the
installation guide may be desirable once the release ships, and a future decision
is needed if an enrolled account ever requires an administrative reset path —
this record deliberately does not authorize one.
