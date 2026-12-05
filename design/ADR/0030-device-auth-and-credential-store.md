---
id: ADR-0030
title: "C4 device authorization and OS credential storage"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - authentication
  - credentials
  - security
summary: "C4 implements only the published device grant and self-revocation, storing the scoped credential in Linux user-scoped systemd-creds with no plaintext fallback."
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
  - ADR-0026
related_adrs:
  - ADR-0010
  - ADR-0017
  - ADR-0026
legacy_ids:
  - cli/0007
  - design/adr/cli/0007-device-auth-and-credential-store.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0030. Historical status is preserved; independent security review and real browser qualification remain open."
---

# ADR 0030 — C4 device authorization and OS credential storage

## 1. Context and problem statement

Upstream S3-03 publishes a headless device grant and an automation-token
self-revocation endpoint. C3 already uses a disposable scoped automation
credential for unattended integration. C4 needs native login, a credential
lifecycle, profile/server isolation and no secret exposure, with Linux desktop
and headless Linux as the first supported platforms. The CLI must not invent an
OAuth server, password login, token endpoint, refresh flow or approval page.

The record carries the legacy status "accepted for the C4 candidate, subject to
upstream Auth UI availability and independent security review." It records the
implemented boundary, not a production claim, and it refines the native
authentication decision in [ADR-0010](0010-native-authentication.md) and the
credential-storage constraint in
[ADR-0026](0026-security-and-portability.md).

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Upstream S3-03 publishes a headless device grant and an automation-token self-revocation endpoint. | Legacy CLI record 0007 (`cli/0007`) | Defines the only authorization operations available to C4 |
| C3 already uses a disposable scoped automation credential for unattended integration. | Legacy CLI record 0007 (`cli/0007`) | The new login flow must coexist with existing explicit token workflows |
| C4 needs native login, a credential lifecycle, profile/server isolation and no secret exposure. | Legacy CLI record 0007 (`cli/0007`) | Drives storage and logout behavior |
| Linux desktop and headless Linux are the first supported platforms. | Legacy CLI record 0007 (`cli/0007`) | Credential storage targets Linux user-scoped `systemd-creds` |
| The CLI must not invent an OAuth server, password login, token endpoint, refresh flow or approval page. | Legacy CLI record 0007 (`cli/0007`) | Prohibits invented authorization mechanisms |
| Implement only `POST /api/v1/auth/device/code`, polling `POST /api/v1/auth/device/token`, and `DELETE /api/v1/auth/automation-tokens/self`. | Legacy CLI record 0007 (`cli/0007`) | Fixes the implemented endpoint set |
| Use the registered public client id `melodee-cli` and only the three published scopes, defaulting to `catalog.read`. | Legacy CLI record 0007 (`cli/0007`) | Limits the requested authority |
| Obey the server polling interval, increase on `slow_down`, and distinguish pending/denial/expiry. | Legacy CLI record 0007 (`cli/0007`) | Correct device-grant flow behavior |
| Bound transient transport retries and never print the device code or access token. | Legacy CLI record 0007 (`cli/0007`) | Prevents retry storms and secret leakage |
| Store the credential with Linux user-scoped `systemd-creds` 256+, in a private state directory, keyed by profile and server URL and validated. | Legacy CLI record 0007 (`cli/0007`) | Fixes the credential store, location and binding |
| There is no plaintext fallback; if the OS store is unavailable, login fails. | Legacy CLI record 0007 (`cli/0007`) | Fails closed rather than degrading security |
| Explicit automation-token sources take precedence and block `auth login`/`logout`. | Legacy CLI record 0007 (`cli/0007`) | Prevents mixed credential sources |
| Logout attempts remote self-revocation first and removes only the selected profile's local credential on success. | Legacy CLI record 0007 (`cli/0007`) | Avoids claiming revocation that did not happen |
| Do not add refresh. | Legacy CLI record 0007 (`cli/0007`) | The published grant has no refresh endpoint |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Published device grant plus Linux user-scoped `systemd-creds` | Uses only published operations; OS-backed credential storage covers desktop and headless systemd hosts without a new Rust dependency (recorded) | Linux systemd 256+ is the supported storage matrix; other platforms fail explicitly | Selected by the legacy record |
| Plaintext or config-file token storage | Not recorded in the legacy record | Violates the no-secret invariant | Rejected |
| Custom encryption or key derivation | Not recorded in the legacy record | Rejected; the record requires the OS store instead | Rejected |
| Secret Service/libsecret-only storage | Not recorded in the legacy record | No headless guarantee and adds a large D-Bus dependency; `systemd-creds` covers desktop and headless systemd hosts without a new Rust dependency | Rejected |
| A password, OAuth or approval endpoint invented by the CLI | Not recorded in the legacy record | Not authorized and not in the contract | Rejected |
| Automatic server-issued refresh | Not recorded in the legacy record | No such upstream operation exists | Rejected |
| Silent `--local-only` on network failure | Not recorded in the legacy record | Would claim revocation that did not happen | Rejected |

## 4. Decision

The CLI implements only `POST /api/v1/auth/device/code`, polling
`POST /api/v1/auth/device/token`, and `DELETE
/api/v1/auth/automation-tokens/self`. Approval and denial remain interactive
session operations for the Auth UI/test harness, not the CLI. It uses the
registered public client id `melodee-cli`, requests only the three published
scopes and defaults to `catalog.read`.

The CLI obeys the server-defined polling interval, increases it on `slow_down`,
treats pending, denial and expiry distinctly, bounds transient transport retries
and never prints the device code or access token. It stores the one-time
credential with Linux user-scoped `systemd-creds` 256+ (`--user`) in a private
state directory, keyed by profile and server URL and validated against the target,
with ciphertext mode 0600 and no plaintext fallback: if the OS store is
unavailable, login fails.

The existing explicit `MELODEE_AUTOMATION_TOKEN`/`--token-file` workflows remain.
An explicit source takes precedence, and `auth login`/`logout` refuse to run while
it is active, preventing mixed sources. Logout attempts remote self-revocation
first and removes only the selected profile's local credential on success. A
server-unavailable logout retains the local credential and fails; `--local-only`
is explicit. A 401/404 is reported as already-invalid and removes local state. No
refresh flow is added, because the published grant issues an expiring automation
credential and no refresh endpoint exists.

## 5. Rationale

Recorded rationale: plaintext or config-file token storage violates the no-secret
invariant; custom encryption and key derivation are rejected in favor of the OS
store; Secret Service/libsecret-only storage has no headless guarantee and adds a
large D-Bus dependency, while `systemd-creds` covers desktop and headless systemd
hosts without a new Rust dependency; a password, OAuth or approval endpoint
invented by the CLI is neither authorized nor in the contract; automatic refresh
has no upstream operation; and a silent `--local-only` on network failure would
claim a revocation that did not happen.

Inferred from the recorded decision text: failing the login when the OS store is
unavailable keeps the "no plaintext fallback" guarantee absolute rather than
conditional on platform detection. This inference is not attributed to the
record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0030-C01 | The CLI MUST implement only `POST /api/v1/auth/device/code`, `POST /api/v1/auth/device/token` polling and `DELETE /api/v1/auth/automation-tokens/self`. | V01 |
| ADR-0030-C02 | Approval and denial MUST remain interactive session operations for the Auth UI/test harness; the CLI MUST NOT implement an approval page. | V02 |
| ADR-0030-C03 | The CLI MUST use public client id `melodee-cli`, request only the three published scopes and default to `catalog.read`. | V03 |
| ADR-0030-C04 | The CLI MUST obey the server polling interval, increase it on `slow_down`, distinguish pending/denial/expiry and bound transient transport retries. | V04 |
| ADR-0030-C05 | The CLI MUST NOT print the device code or access token. | V05 |
| ADR-0030-C06 | Credentials MUST be stored with Linux user-scoped `systemd-creds` 256+ (`--user`) in a private state directory, keyed by profile and server URL, validated against the target, with ciphertext mode 0600. | V06 |
| ADR-0030-C07 | There MUST be no plaintext fallback; if the OS credential store is unavailable, login MUST fail. | V07 |
| ADR-0030-C08 | Explicit `MELODEE_AUTOMATION_TOKEN`/`--token-file` workflows MUST take precedence, and `auth login`/`logout` MUST refuse to run while one is active. | V08 |
| ADR-0030-C09 | Logout MUST attempt remote self-revocation first and remove only the selected profile's local credential on success. | V09 |
| ADR-0030-C10 | A server-unavailable logout MUST retain the local credential and fail; `--local-only` MUST be explicit; a 401/404 MUST be reported as already-invalid and remove local state. | V10 |
| ADR-0030-C11 | The CLI MUST NOT add a refresh flow. | V11 |
| ADR-0030-C12 | Unsupported non-Linux platforms MUST fail explicitly. | V12 |

## 7. Consequences and trade-offs

### Positive consequences

- Native login uses only published authorization operations.
- Credentials are OS-protected with no plaintext fallback and are scoped per
  profile and server.
- Logout behavior aligns local state with successful remote revocation.
- Explicit automation-token workflows remain available and cannot be mixed with
  device credentials.

### Negative consequences and risks

- Linux systemd 256+ is the supported C4 storage matrix; other platforms fail
  explicitly.
- Browser approval still requires the upstream Auth UI and a production
  verification URI.
- The device token response exposes no account id, so stored status reports it
  unavailable.
- Independent security review and real browser qualification remain open; the
  record documents an implemented boundary, not a production claim.

### Compatibility and product behavior

The record adds a device-login path alongside the existing explicit automation
token workflows and does not remove them. It introduces no refresh behavior and
no CLI-side approval page. Non-Linux platforms are explicitly unsupported for C4
credential storage. No server contract change is made by this record.

## 8. Security, privacy and data integrity

The record is primarily a security decision. It limits authorization to the
published device grant and self-revocation endpoint, uses the registered public
client id and only published scopes, and defaults to `catalog.read` to avoid
requesting excess authority. Device codes and access tokens are never printed.
The credential is stored under Linux user-scoped `systemd-creds` 256+ with
ciphertext mode 0600 in a private state directory, bound to profile and server URL
and validated against the target, with no plaintext fallback; a missing OS store
fails login. Logout must revoke remotely before removing local state, a failed
revocation retains the credential, and a 401/404 is reported as already-invalid.
These controls prevent secret disclosure and stale local authorization claims.

## 9. Performance, memory and operational implications

No performance or memory measurement is recorded. The device flow is interactive
and bounded by the server polling interval and a bounded transient-retry policy.
Operational implications are that Linux systemd 256+ hosts are the supported
storage matrix, the profile/server binding must match for the credential to be
used, and a server-unavailable logout fails rather than silently clearing local
state. Browser approval depends on the upstream Auth UI and a production
verification URI.

## 10. Implementation, migration and recovery

Implemented as the device-grant login using the three published endpoints, with
`melodee-cli` as the public client id, three published scopes and `catalog.read`
as the default, server-interval polling with `slow_down` handling, bounded
retries and no secret printing. The credential is stored with user-scoped
`systemd-creds` 256+ and revoked remotely on logout, with explicit `--local-only`
as the only local-only path. Explicit `MELODEE_AUTOMATION_TOKEN`/`--token-file`
workflows take precedence and block login/logout while active. Recovery of a
failed remote revocation is to retry while the local credential is retained; a
401/404 is treated as already-invalid and local state is removed. The record
migrated from `design/adr/cli/0007-device-auth-and-credential-store.md` to the
canonical flat directory on 2026-12-05; pre-migration recovery is a Git operation
on the migration change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0030-C01 | Review of CLI auth paths against the published device endpoints | Only the three published endpoints are used | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0030-C02 | Review that the CLI exposes no approval/denial page or endpoint | Approval and denial remain Auth UI/test-harness operations | Planned — no execution evidence recorded |
| V03 | ADR-0030-C03 | Review of the client id and requested scope set | `melodee-cli` and three published scopes; default `catalog.read` | Planned — no execution evidence recorded |
| V04 | ADR-0030-C04 | Device-flow tests for interval, `slow_down`, pending/denial/expiry and retry bounds | Server interval is honored and states are distinct and bounded | Planned — no execution evidence recorded |
| V05 | ADR-0030-C05 | Output and log review during the device flow | Device code and access token are never printed | Planned — no execution evidence recorded |
| V06 | ADR-0030-C06 | Credential-store tests on a Linux systemd 256+ host including profile/server binding and mode checks | Credential is stored under `systemd-creds` with mode 0600 and correct binding | Planned — no execution evidence recorded |
| V07 | ADR-0030-C07 | Test with the OS credential store unavailable | Login fails; no plaintext fallback is written | Planned — no execution evidence recorded |
| V08 | ADR-0030-C08 | Test that an explicit token source takes precedence and blocks login/logout | Explicit source wins; mixed sources are prevented | Planned — no execution evidence recorded |
| V09 | ADR-0030-C09 | Logout tests for successful remote revocation and local removal | Local credential is removed only after successful revocation | Planned — no execution evidence recorded |
| V10 | ADR-0030-C10 | Logout tests for server-unavailable and 401/404 responses, including `--local-only` | Unavailable server retains and fails; 401/404 removes local state; local-only is explicit | Planned — no execution evidence recorded |
| V11 | ADR-0030-C11 | Review that no refresh endpoint or refresh flow exists | No refresh flow is added | Planned — no execution evidence recorded |
| V12 | ADR-0030-C12 | Test credential storage on an unsupported platform | Unsupported platform fails explicitly | Planned — no execution evidence recorded |

Independent security review and real browser qualification remain open, as the
legacy record states; no check is claimed as Passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0010](0010-native-authentication.md) | Implements the native authentication decision for the CLI device-login client |
| Refines | [ADR-0026](0026-security-and-portability.md) | Implements the OS credential protection and no-secret constraints |
| Related | [ADR-0010](0010-native-authentication.md) | The authentication and credential-separation decision this client follows |
| Related | [ADR-0017](0017-session-refresh.md) | Session refresh for browser/native sessions; this record deliberately adds no CLI refresh |
| Related | [ADR-0026](0026-security-and-portability.md) | The secure, recoverable portability constraints applied to C4 |
| Reference | [ADR-0025](0025-contract-first.md) | The contract authority that limits the CLI to published operations |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: accepted for the C4 candidate, subject to upstream Auth UI availability and independent security review | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0030 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision
and preserves the recorded qualification conditions.

Outstanding items:

- Independent security review and real browser qualification remain open; this
  record documents an implemented boundary, not a production claim.
- Browser approval still requires the upstream Auth UI and a production
  verification URI.
- The device token response exposes no account id, so stored status reports it
  unavailable.
- Non-Linux credential storage is unsupported and fails explicitly.
- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0030).
- No test output is cited; verification is Planned, not Passed.
