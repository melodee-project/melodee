---
title: "Operational notes"
sidebar_label: "Operations"
slug: "/melodee-admin-ui/operations/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.13</code>. License MIT. Status: release candidate 2026.12.13; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

These notes are for an operator of the `2026.12.11` administration client. They do
not replace the API runbook and do not authorize production changes.

## Routine checks

1. **System Status** — verify liveness is `ok`, the served OpenAPI version/SHA-256
   matches the Admin UI's vendored contract, and authentication/bootstrap state
   is expected. Liveness is not readiness. Uptime is the time since the API
   process reported its start; latency is not reported.
2. **Doctor** — run the bounded, read-only checks (database and pool, migration
   ledger, clock skew, per-volume storage reachability, job backlog, SMTP
   handshake, provider circuits, compatibility credentials and configuration
   warnings). Each result names an actionable remediation; Doctor never restarts
   a service, retries a job or changes configuration.
3. **Configuration** — review the effective environment configuration grouped by
   section. Non-secret values are visible; a secret is shown only as configured or
   absent. Configuration is validated at startup, so any change requires a restart
   and there is no configuration-write control.
4. **Dashboard** — review the real catalog/job/storage/quality summaries, failed
   jobs, failed notification deliveries and open provider circuits. Missing
   reports are shown as unavailable, not zero.
5. **Jobs / Schedules** — inspect active work, eligible cancellation/retry and
   upcoming schedules. Retirement is soft and preserves history.
6. **Storage** — inspect volume status and asset availability, quarantines and
   preferred media. A move is queued as a durable job; verify completion before
   relying on the new location.
7. **Users & Access** — review account status, capability grants and sessions.
   Administrative capability changes are server-enforced and audited.
8. **Credentials** — revoke automation/compatibility credentials promptly when a
   device or script is retired. A one-time secret cannot be recovered.

## Safe change practice

- Treat a `403` as a capability boundary; ask an account administrator for the
  exact capability. Do not attempt console/API workarounds.
- Treat a `409` as a stale revision: re-read the record and compare before
  resubmitting. Never blindly retry a destructive action.
- A timeout means the outcome is unknown. Re-read the affected job/account/asset
  before deciding whether to act again. Mutations are not retried automatically.
- Use the operation's explicit reason and the typed confirmation phrase. These
  are recorded in audit evidence (the typed phrase itself is not sent unless the
  request schema defines it).
- Do not screenshot or copy one-time secrets. The UI clears them from application
  state and history immediately; closing the view discards them permanently.

## Monitoring and diagnostics

- The bounded metrics preview on System Status is process/build/readiness data,
  not an audit log. Download the text only for an approved diagnostic channel.
- There is no restart, update, log-tail, audit-feed, backup/restore or
  configuration-mutation control in this UI. Perform those operations through the
  documented API/operator tooling with separate authorization.
- Do not place private mount paths, tokens, account identifiers or raw provider
  payloads in tickets or screenshots. The UI suppresses private mount paths and
  sanitizes error details, but operator care is still required.

## Guarded capabilities

Correction import apply, artwork pruning and quality reassessment are implemented
with explicit server-confirmed bounds and audit. During an incident, do not bypass
their confirmations from the browser console; use the page's dry run/preview and
the API/operator tooling with owner approval. See
[`../design/evidence/implementation/contract-gaps.md`](https://github.com/melodee-project/melodee/blob/main/admin-ui/design/evidence/implementation/contract-gaps.md).

## Qualification status

The client is qualified against the pinned API commit with disposable synthetic
PostgreSQL, temporary volumes and synthetic metadata/object bytes only. Real
media, NAS/NFS, production providers and delivery channels require separate
qualification, and an independent security review is outstanding. Do not describe
the deployment as production-qualified based on this evidence.
