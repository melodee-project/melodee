---
title: "Configuration"
sidebar_label: "Configuration"
slug: "/melodee-cli/configuration/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-cli" data-source-path="cli">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/cli">melodee-project/melodee</a> under <code>cli/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.14</code>. License MIT. Status: source candidate 2026.12.14; container image published to GHCR with a pinned digest; native release archives remain unpublished and unsigned; complete gate and disposable live suite are the qualification authority; not production-qualified. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Profiles contain only connection URLs and the explicit unauthenticated HTTP opt-in. They do not contain credentials. By default the CLI uses `$XDG_CONFIG_HOME/melodee/config.toml` when XDG is absolute, otherwise `$HOME/.config/melodee/config.toml`. An explicit `--config /path/config.toml` overrides it. The first added profile becomes active.

```bash
melodee profile add development --url http://localhost:3000
melodee profile add home --url https://melodee.example.test
melodee profile list
melodee profile use home
melodee profile show
melodee status --profile development
melodee status --server https://melodee.example.test --timeout-secs 15
```

Use the actual API address; the example port is illustrative, not a deployment assumption. The server URL can include a reverse-proxy base path. Non-loopback HTTP requires explicit `--allow-http` for unauthenticated health only. Authenticated operations require HTTPS on a non-loopback origin even with `--allow-http`; the CLI refuses to send a bearer token there. Prefer HTTPS. No TLS bypass, query or credentials in URLs. `--server` and `--profile` conflict. `--server` is temporary. `--allow-http` on profile add persists the opt-in for that profile.

Writes are staged and use a cooperative `.lock` file adjacent to config. A failed/duplicate add does not overwrite the previous file. After an interrupted process, inspect for active writers before manually removing a stale lock; do not delete a lock while another process is writing. Use a private, trusted configuration directory.

## Native authentication and stored credentials

Two published credential families are supported, and the CLI keeps them distinct:

1. **Automation credential (Personal Access Token / PAT)** — You can mint a
   scoped, named, expiring PAT in the Auth UI (`/auth/account/automation`) or Admin
   UI (`/admin/integrations/automation/new`) and pass it to automation or AI
   agents via `--token-file` (mode `0600`) or `MELODEE_AUTOMATION_TOKEN`. You can
   also obtain a 30-day scoped automation credential interactively with
   `melodee auth login`, which uses the upstream device authorization grant. It
   requests `catalog.read` by default; add only the scopes needed. The supported
   vocabulary is `catalog.read`, `catalog.favorite.write`,
`playback.report`, `reporting.read`, `operations.read`, `operations.write`,
`catalog.admin.read`, `catalog.admin.write`, `providers.read`, `providers.write`,
`listener.read` and `listener.write` (the shared `AutomationScope` vocabulary).
Administrative scopes still require the matching account capability
(`admin_reports`, `admin_jobs`, `admin_storage`, `admin_catalog`,
`admin_providers`, `admin_accounts`); a credential scope never grants a capability
the account lacks. The listener scopes reach only the owning account's playlists,
MQL, listening history, personal notifications, shares and user-state import or
export; `providers.read|write` cover provider-circuit administration, and the job
collection uses `operations.read`. The server supplies the user code, an absolute verification URI
and approval details, the polling interval and a one-time **30-day scoped**
credential. The CLI obeys the interval (increasing it on `slow_down`),
distinguishes pending, denial and expiry, and makes bounded retries on transient
network errors. This credential is **not refreshable**; after expiry or
revocation, run `auth login` again.

2. **Interactive native session** — `melodee auth login --method magic-link
--email EMAIL` requests a magic link, then confirms its one-time 64-hex token as a
native client (from `--link-token-file` or stdin). The API returns a native bearer
only to requests without browser `Origin`/`Sec-Fetch-*` headers; the CLI never
reads a browser cookie or a browser JSON body. This session carries the account's
rights, has a `rotateAtMillis` deadline and an absolute family expiry, rotates
through `POST /auth/refresh`, and ends through `POST /auth/logout`. The CLI
rotates before the deadline at client construction and, after one `401`, performs
exactly one refresh and one bounded retry.

Before a one-time device code or magic link is requested, `auth login` runs a
credential-store preflight: the CLI checks that `systemd-creds` is 256+ and
performs a real encrypt/decrypt round trip. A missing or unusable backend is
reported as a storage configuration error **before** the operator approves
anything, never as a misleading transport error. The packaged Debian CLI
container does not include systemd, so interactive login is a native-Linux
workflow; the container is documented as automation-only (`--token-file` or
`MELODEE_AUTOMATION_TOKEN`). `melodee doctor` reports
`credential_store.{backend,available,detail}` without printing a token.

The selected credential is stored with the Linux user-scoped `systemd-creds`
store (systemd 256+), encrypted with the host/TPM key, in
`$XDG_STATE_HOME/melodee/cli-credentials` (or
`$HOME/.local/state/melodee/cli-credentials`). The directory is private and each
ciphertext file is mode 0600. Files are keyed by profile and server URL; the
stored metadata is checked against the selected target before use, so one
server's credential is never sent to another. There is **no plaintext fallback**:
if the OS store is unavailable, login fails instead of writing a plaintext token.
Only Linux + systemd-creds 256+ is supported; other platforms are not claimed.

`auth whoami` prints the effective principal, capabilities and delegated scopes
reported by `GET /api/v1/auth/principal` (for `--token-file`,
`MELODEE_AUTOMATION_TOKEN`, device credentials or interactive sessions).
`auth status` reports the credential type, account, scopes or rotation deadlines
and the store without printing the token; `--verify` authenticates against
`GET /api/v1/auth/principal` and `GET /api/v1/capabilities`. `auth revoke-self --yes`
revokes the currently active Personal Access Token (PAT) through
`DELETE /api/v1/auth/automation-tokens/self` (and deletes the local credential if
stored via device login). `auth logout` calls the appropriate published endpoint
(`/auth/automation-tokens/self` or `/auth/logout`) and removes the local credential
only after the server accepts revocation. If the server is unavailable the local
credential is retained and the command fails; `--local-only` explicitly removes it
without remote revocation. `auth refresh` is valid only for an interactive
session; asking it to refresh a device-grant automation credential is an explicit
configuration error.

The API returns an absolute `{MELODEE_PUBLIC_BASE_URL}/auth/device` verification
URI and a consent-details response (account, client, scopes, expiry). Approval is
performed by an authorized recent session/Auth UI; the CLI never approves or
escalates itself. The real browser Auth UI and independent security review remain
qualification gates, not implementation claims.

### Scope boundary

The current authorization table permits scoped automation credentials on catalog,
favorite, playback-report, reporting, operations, provider, catalog-administration
and listener routes. A device credential reaches playlists, MQL, listening
history, personal notifications, shares and user-state portability only with
`listener.read` or `listener.write`; the account boundary still applies to every
handler. Reporting reads and `admin now-playing` use `reporting.read`; jobs,
schedules, job events, metrics, configuration, Doctor and notifications use
`operations.read|write`; provider circuits use `providers.read|write`; catalog
edits and both merge journals use `catalog.admin.read|write`. Account, storage,
report-snapshot creation, review bulk-delete and authentication-mail routes are
interactive-session-only. Account-security management, automation-token
management and compatibility-credential management also remain
interactive-session-only; the CLI surfaces that as
`INTERACTIVE_SESSION_REQUIRED` and never bypasses it.

## TLS trust for private certificate authorities

The CLI always verifies TLS certificates. To trust a private development CA, pass
an additional PEM bundle; the roots are **added** to the bundled public roots and
verification stays on:

```bash
melodee --ca-file ~/.config/melodee/private-ca.pem server status
```

The same bundle can be supplied with `MELODEE_CA_FILE`, `MELODEE_CA_BUNDLE` or
`SSL_CERT_FILE` (in that precedence order after `--ca-file`). A bundle may contain
several concatenated `CERTIFICATE` blocks; an unreadable or invalid bundle fails
with a configuration error naming the file. There is deliberately no flag,
environment variable or profile field that disables verification or accepts an
invalid certificate. The Debian CLI container inherits these variables from its
environment; mount the bundle read-only and pass `MELODEE_CA_FILE` (or the
equivalent) to the container.

## C3 test/automation credential

The documented disposable scoped automation credential remains supported for
initial C3 integration and unattended automation. It is not production
authentication and is not stored in the TOML profile.

```bash
export MELODEE_AUTOMATION_TOKEN="$(cat /run/secrets/melodee-test-token)"
# or a regular file with mode 0600:
melodee --token-file ~/.config/melodee/token favorite list
```

The token may not be passed as a command-line value. `--token-file` and the
environment variable are mutually exclusive; the file must be a regular,
non-symlink file with no group/world permissions. Tokens are sent only as an
`Authorization: Bearer` header to loopback or HTTPS origins, never through
redirects or to another origin, and are never printed or written to config.
Browser-only OAuth/passkey ceremonies remain browser-owned. Explicit tokens take
precedence over a stored login, and `auth login`/`auth logout` refuse to run while
one is active so the CLI never silently mixes credential sources. A `--token-file`
may contain either an automation credential or a native session bearer supplied by
an external authorized process; the CLI never writes such a file.
