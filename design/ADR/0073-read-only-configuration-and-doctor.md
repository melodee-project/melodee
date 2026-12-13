---
id: ADR-0073
title: "Read-only configuration view, System Doctor and a default administrator security inbox"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - operations
  - configuration
  - diagnostics
  - notifications
  - security
summary: "Configuration remains an environment-only startup input exposed through a redacted read-only view; System Doctor validates connectivity and configuration with bounded checks; administrator accounts receive an in-app warning subscription by default and security events fan out to it."
date_recorded: "2026-12-12"
date_proposed: "2026-12-12"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0008
  - ADR-0016
  - ADR-0070
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-12. Implemented with migration 0102, configuration and Doctor endpoints/pages, CLI `admin configuration` and `admin doctor`, default subscriptions at bootstrap/invite and security-event fan-out. V03 bootstrap default-subscription coverage remains a verification follow-up, not an acceptance gap."
---

# ADR 0073 — Read-only configuration view, System Doctor and a default administrator security inbox

## 1. Context and problem statement

Administrators had no place to see the effective configuration or validate that
the deployment could use what was configured. System Status reported liveness,
readiness and a few metrics, but not migration state, clock skew, per-volume
reachability, job backlog, live SMTP connectivity or compatibility readiness.
The in-app notification channel existed but was opt-in and no account had a
default subscription, so an administrator who never opened Notification
Preferences saw no operational or security events. The owner asked for a
configuration view, a Doctor, and notifications of errors and priority security
concerns.

Configuration is currently a process-start environment input validated fatally
at startup. There is no configuration table and no write path.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Configuration must remain explicit and auditable | `api/src/config.rs` | Do not add a hidden configuration store |
| Never expose secrets or connection strings | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Redact every secret value |
| In-app and SMTP notifications are Core | [DECISIONS D27](../../api/design/DECISIONS.md) | Default the in-app channel for administrators |
| Additive `/api/v1` contract | [ADR-0016](0016-ecosystem-versioning.md) | Two read-only operations |
| Admin surfaces use server capability authority | existing route policy | `admin_jobs` + `operations.read` |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Writable configuration stored in PostgreSQL | No restart to change | Needs a new persistence/secret model and restart semantics; contradicts startup validation | Rejected for now; requires a separate ADR |
| Environment-only read-only view | Truthful, no new secrets at rest | Changes still require a restart | Selected |
| Reuse System Status for Doctor checks | No new page | Status is a liveness summary; detailed checks need their own report | Rejected |
| Leave in-app notifications opt-in | No surprise | The reported problem (no notifications) persists | Rejected |
| Default every channel on | Maximum visibility | Email/Telegram may be unconfigured or noisy | Rejected; only `in_app` at warning |

## 4. Decision

1. `GET /api/v1/admin/configuration` returns the effective environment
   configuration grouped into sections. Non-secret values are shown; every
   secret is represented only as configured or absent, with no DSN, token or
   password. The response states that a restart applies changes.
2. `GET /api/v1/admin/doctor` returns bounded checks for version, database
   connectivity and pool, migration ledger, clock skew, storage volumes, job
   backlog, SMTP configuration and a live handshake, provider circuits,
   compatibility credentials and configuration warnings. Each check has a
   stable key, status, summary, detail, remediation and optional latency.
3. Both surfaces are read-only, require `admin_jobs`, and permit an
   `operations.read` automation credential. Doctor never restarts, deletes or
   rewrites anything.
4. Migration 0102 gives every existing active account holding an administrative
   capability an enabled `in_app` subscription at `warning` severity if it has
   none. Bootstrap and invitation provisioning create the same default. An
   administrator may disable or raise the threshold at any time.
5. Security-relevant `auth_event` kinds (replay, revocation, recovery, identity
   link/unlink, contact retirement and non-success outcomes) and capability or
   session changes publish `security.auth_event` / `security.capability_changed`
   notifications. No token, contact address or credential value is included.
6. The Admin UI adds **System → Doctor** and **System → Configuration** and an
   unread-count notification bell; both pages are capability-gated.

The owner accepted the read-only configuration stance and the default
subscription on 2026-12-12.

## 5. Rationale

A redacted projection is the only view that can be built without inventing a
configuration store or a secret-rotation model. Doctor turns the operator's
question into explicit checks with remediation, and the SMTP handshake is the
one way to prove that configured mail actually works. Warning-level in-app
defaults give administrators the events the owner expected without enabling
unconfigured email or Telegram. Keeping the bell and inbox in the existing
account-scoped notification table avoids a second notification model.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0073-C01 | Configuration output MUST NOT contain a secret, DSN, token or password | V01 |
| ADR-0073-C02 | Doctor MUST be read-only and bounded | code review; V02 |
| ADR-0073-C03 | Both operations MUST require `admin_jobs` and an interactive or `operations.read` caller | contract inventory test |
| ADR-0073-C04 | An administrator MUST receive in-app warnings by default unless they opt out | V03 |
| ADR-0073-C05 | Security notifications MUST NOT include a token, contact address or secret | V04 |
| ADR-0073-C06 | The notification bell MUST NOT break the shell when the inbox read fails | UI review/test |

## 7. Consequences and trade-offs

### Positive consequences

- Operators can see the effective configuration and validate connectivity.
- Configuration warnings and compatibility readiness are visible in one place.
- Security and failure notifications reach administrators without setup.

### Negative consequences and risks

- Configuration cannot be changed from the UI; the page must say so clearly.
- Doctor's live SMTP check depends on outbound connectivity and can time out.
- A default subscription increases inbox volume; warning severity and
  deduplication bound it.
- An operator might mistake the read-only view for a management surface.

### Compatibility and product behavior

Additive endpoints and additive UI navigation. Existing notification preferences
still override the default. No stored data changes except the new default
subscription rows and the new review-link columns from ADR-0072.

## 8. Security, privacy and data integrity

Configuration values are read from the process environment; secrets are never
serialized. Doctor reports only bounded diagnostic strings and never a secret,
full DSN or account inventory. The notification summary contains an event kind
and outcome, not a credential. Both endpoints require `admin_jobs`; the
notification inbox is account-scoped. No binary object is introduced.

## 9. Performance, memory and operational implications

Configuration is an environment read and section assembly. Doctor performs one
database ping, one migration preflight, one clock query, a bounded storage
identity probe, one job count, one mail health read plus an optional 8-second
SMTP handshake, one provider-circuit read, one compatibility count and an
environment audit. Checks are independent and return even when one fails. The
bell polls at most once per minute while the tab is visible and on focus.

## 10. Implementation, migration and recovery

- `api/src/http/api/configuration.rs`, `api/src/http/api/doctor.rs`.
- Routes and capability/scope classification in `api/src/http/api/mod.rs`.
- `api/src/mail.rs::verify_connection` for the SMTP probe.
- Migration 0102 default subscriptions; bootstrap and invitation inserts.
- `api/src/auth/management.rs` and admin account handlers publish security
  notifications.
- Admin UI pages, navigation, router, endpoints and fixtures.
- Rollback: disable the pages and drop the default rows; no destructive data
  migration is involved.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0073-C01 | `configuration_and_doctor_are_read_only_and_never_expose_secrets` | secret value null; no DSN text | Passed |
| V02 | ADR-0073-C02 | same test plus code review | doctor returns checks; no mutation | Passed |
| V03 | ADR-0073-C04 | migration/bootstrap/invitation review | default `in_app` warning row exists | Passed (code review); bootstrap integration pending |
| V04 | ADR-0073-C05 | `security_events_reach_a_subscribed_administrator_inbox` | security item delivered, no secret | Passed |
| V05 | ADR-0073-C03 | `contract_api` inventory and scope tests | operations classified and gated | Passed |
| V06 | ADR-0073-C06 | Admin UI test/build; bell failure path review | shell remains usable | Passed (build); unit test pending |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects; secret discipline |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive contract operations |
| Related | [ADR-0070](0070-existing-account-invitation-reissue.md) | Invitation provisioning path also creates the default subscription |
| Requirement | [DECISIONS D27](../../api/design/DECISIONS.md) | In-app and SMTP notifications are Core |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-12 | Proposed | Coding agent | Owner objective: configuration management view and Doctor; notifications of errors/security |
| 2026-12-12 | Accepted | Project owner | Owner instruction: all ADRs are approved. V03 bootstrap coverage remains a follow-up. |

## 14. As-built reconstruction and outstanding decisions

Not a reconstruction. The earlier system status surface had no governing ADR;
this record covers the new read-only configuration and Doctor decisions.
Outstanding: owner confirmation of the read-only configuration stance (versus a
future restart-safe write model) and of warning-level in-app defaults.
