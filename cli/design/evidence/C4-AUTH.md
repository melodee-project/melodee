# C4 — native authentication evidence

**Status:** implemented and live-qualified against a disposable API. **Not** a
production browser-auth or independent security qualification: the browser Auth
UI, real provider/device matrix and S3-05 review remain external. Approval in the
harness uses an authorized disposable session; the interactive path uses a
loopback SMTP sink.

## Contract

| Item | Value |
|---|---|
| Upstream tag / commit | `v1.0.0` / `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| Artifact | OpenAPI 3.1.0, contract `1.0.0`, URL major `1` |
| SHA-256 | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |

Two credential families are implemented, and the CLI keeps them distinct.

### Device grant — scoped automation credential

- Registered public client id `melodee-cli` (overridable with `--client-id`).
- Requested scopes are the eight published values; default is least-privilege
  `catalog.read`. Granted scopes must be a subset of those requested.
- The server supplies `deviceCode`, `userCode`, an absolute
  `{publicBase}/auth/device` URI, `expiresIn` and `interval`. The CLI prints the
  absolute URI/user code on stderr and never prints the device code.
- Polling obeys the interval, increases it on `slow_down`, distinguishes pending,
  denial and expiry, and makes at most three consecutive transport retries.
- The issued credential is a **30-day scoped automation credential**. It is not
  an interactive session and is **not refreshable**; after expiry or revocation,
  run `auth login` again.
- The token is validated (`tokenType` Bearer, non-empty scopes, token shape,
  requested-scope subset) before storage. If storage fails after issuance, the
  CLI best-effort self-revokes it and reports `AUTH_STORE_FAILED`.
- Revocation is `DELETE /api/v1/auth/automation-tokens/self`; local removal occurs
  only after the server accepts. A lost poll response followed by expiry warns
  that a credential may exist.

### Native interactive session — magic link / bootstrap

- `POST /api/v1/auth/magic-links` requests delivery; the raw link goes only to the
  configured email. The CLI reads the 64-hex token from a private
  `--link-token-file` or stdin.
- `POST /api/v1/auth/magic-links/confirm` is called **without** browser
  `Origin`/`Sec-Fetch-*` headers, so the API returns `NativeSession`
  (`token`, `rotateAtMillis`, `sessionExpiresAtMillis`, `accountId`) rather than
  cookies. The CLI never reads a browser cookie or browser body.
- `POST /api/v1/auth/bootstrap` with the one-time 64-hex installation code is the
  same native shape and is stored the same way.
- Rotation uses `POST /api/v1/auth/refresh` with the current token. The previous
  credential is consumed; a replay is rejected and can revoke the family. The CLI
  rotates before the deadline at client construction and, after one `401`,
  performs exactly one refresh and one bounded retry.
- Session logout uses `POST /api/v1/auth/logout`; local removal occurs after
  success. If the server already considers it invalid, the local copy is removed
  with an explicit already-invalid report.
- Account-management routes (sessions/identities/passkeys/automation/compat) are
  interactive-only; `auth automation issue` and `auth identities unlink` also
  require recent authentication, satisfied by a fresh magic-link/refresh.

## Credential storage

Linux user-scoped `systemd-creds` (systemd 256+, `--user`) encrypts a JSON
credential with the host/TPM key. There is **no plaintext fallback**.

- Path: `$XDG_STATE_HOME/melodee/cli-credentials/*.cred`, or
  `$HOME/.local/state/melodee/cli-credentials`.
- Directory 0700; ciphertext 0600; regular file, no symlinks; bounded size.
- Filename = SHA-256(profile + server URL); encrypted metadata is validated
  against the selected target before use, preventing cross-server reuse.
- Schema 2 records credential family (`automation`/`session`), account id,
  rotation deadline and absolute session expiry; schema 1 remains readable.
- The token is not in TOML, arguments, stdout/stderr, reports or Git. The device
  response has no account id, so automation status reports `account_id: null`;
  the interactive session reports its account.
- Expired credentials are rejected with an actionable re-login error;
  `auth status` reports expiry without contacting the server.
- Explicit `MELODEE_AUTOMATION_TOKEN`/`--token-file` takes precedence; `auth
  login`/`logout` refuse to run while one is active.

## Commands

```bash
# Automation (device grant)
melodee --profile home auth login --scope catalog.read
melodee --profile home auth status --verify
melodee --profile home auth logout

# Interactive native session
melodee --profile home auth login --method magic-link --email you@example.test
melodee --profile home auth refresh
melodee --profile home auth logout

# Account security (interactive)
melodee auth methods
melodee auth sessions list
melodee auth passkeys list
melodee auth automation issue --name script --purpose "CI" \
  --scope catalog.read --out token.json --yes
melodee auth compatibility create --protocol subsonic --label player \
  --out credential.json --yes
```

`auth login` writes a JSON report with no token to stdout and instructions on
stderr. It never opens a browser, approves, denies or escalates anything. One-time
automation/compatibility secrets are written only to a private `--out` file.

## Live checks

The disposable harness verifies device authorization (absolute URI, approval
account/client/scope details, pending, slow-down, approval, one-time token,
replay rejection, denial, forced expiry), encrypted storage, profile isolation,
read-scope denial and self-revocation. It also performs a real magic-link login
through a loopback SMTP sink, session status/refresh, account-security
inventory and automation/compatibility credential issue/revoke, and session
logout. The report is sanitized.

## External gates

- Real browser Auth UI, production `MELODEE_PUBLIC_BASE_URL`, provider/device
  matrix and independent S3-05 security review.
- Non-Linux OS credential storage is not advertised; only Linux systemd-creds
  256+ is claimed.
- The disposable C3 test credential cannot self-revoke (documented API behavior);
  C4 device/session credentials can. This is not a regression.
