# ADR 0007 — C4 device authorization and OS credential storage

Status: accepted for the C4 candidate, subject to upstream Auth UI availability
and independent security review.

## Context

Upstream S3-03 publishes a headless device grant and an automation-token
self-revocation endpoint. C3 already uses a disposable scoped automation
credential for unattended integration. C4 needs native login, a credential
lifecycle, profile/server isolation and no secret exposure, with Linux desktop
and headless Linux as the first supported platforms. The CLI must not invent an
OAuth server, password login, token endpoint, refresh flow or approval page.

## Decision

- Implement only `POST /api/v1/auth/device/code`, polling
  `POST /api/v1/auth/device/token`, and `DELETE
  /api/v1/auth/automation-tokens/self`. Approval/denial remain interactive
  session operations for the Auth UI/test harness, not the CLI.
- Use the registered public client id `melodee-cli`; request only the three
  published scopes; default to `catalog.read`.
- Obey the server-defined polling interval, increase it on `slow_down`, and treat
  pending/denial/expiry distinctly. Bound transient transport retries. Never
  print the device code or access token.
- Store the one-time credential with Linux user-scoped `systemd-creds` 256+
  (`--user`), in a private state directory, keyed by profile + server URL and
  validated against the target. Ciphertext mode 0600. **No plaintext fallback**;
  if the OS store is unavailable, login fails.
- Keep explicit `MELODEE_AUTOMATION_TOKEN`/`--token-file` workflows. An explicit
  source takes precedence and `auth login`/`logout` refuse to run while it is
  active, preventing mixed sources.
- Logout attempts remote self-revocation first and removes only the selected
  profile's local credential on success. A server-unavailable logout retains the
  local credential and fails; `--local-only` is explicit. 401/404 is reported as
  already-invalid and removes local state.
- Do not add refresh: the published grant issues an expiring automation
  credential and no refresh endpoint exists.

## Rejected alternatives

- **Plaintext or config-file token storage:** violates the no-secret invariant.
- **Custom encryption/key derivation:** rejected; use the OS store.
- **Secret Service/libsecret-only storage:** no headless guarantee and adds a
  large D-Bus dependency; `systemd-creds` covers desktop and headless systemd
  hosts without a new Rust dependency.
- **Password/OAuth/approval endpoint invented by the CLI:** not authorized and
  not in the contract.
- **Automatic server-issued refresh:** no such upstream operation.
- **Silent `--local-only` on network failure:** would claim revocation that did
  not happen.

## Consequences

Linux systemd 256+ is the supported C4 storage matrix; other platforms fail
explicitly. Browser approval still requires the upstream Auth UI and a production
verification URI. The device token response exposes no account id, so stored
status reports it unavailable. Independent security review and real browser
qualification remain open; this ADR records the implemented boundary, not a
production claim.
