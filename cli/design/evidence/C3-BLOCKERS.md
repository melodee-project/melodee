# C3 — secured client dependency record

**Status: RESOLVED for C3, C4 device/storage and C6 administrative scope.** The
remaining external items are real browser/device-matrix qualification, independent
security review, C5 contracts and C7 release work.

## Resolved

1. **Authoritative contract.** Upstream committed HEAD `480eb9e0082e0fde6e2a4a0942cca86600f2905e`
   publishes OpenAPI 3.1 contract `1.0.0`, URL major `1`, served at
   `GET /api/v1/openapi.json`. The CLI vendors the exact bytes
   (SHA-256 `98abbf13…2f34`), checks drift in the gate, and compares the served
   artifact in the live suite.
2. **Initial test authentication.** Upstream documents a disposable scoped
   automation credential (`MELODEE_ALLOW_TEST_CREDENTIALS`,
   `MELODEE_TEST_AUTOMATION_TOKEN`, `MELODEE_TEST_AUTOMATION_ACCOUNT`,
   `MELODEE_TEST_AUTOMATION_SCOPES`) in `docs/cli-bootstrap.md`. The CLI sends it
   only as a normal bearer credential; no database access or custom auth exists.
3. **Cross-repository authorization.** The owner authorized C3/S1-06
   integration. The live harness builds a clean archive of committed upstream
   code, an isolated PostgreSQL cluster, a temporary Storage Volume and synthetic
   media, and cleans everything up.
4. **Credential scope/isolation.** The live suite verifies read-only scope denial
   (`403 forbidden` with correlation id), account isolation, missing/unknown
   credentials and a fixture-revoked credential.

## C4 resolved in this candidate

- Native device login (`/auth/device/code`, `/auth/device/token`) with registered
  public client, scoped request, polling interval/pending/slow-down/denial/expiry.
- Encrypted Linux credential storage through user-scoped `systemd-creds` 256+,
  profile/server isolation and no plaintext fallback.
- `auth status`, remote-revoking `auth logout` and explicit `--local-only`.
- Live approval via an authorized recent disposable session; self-revocation,
  replay rejection, scope denial, interruption and profile isolation checked.

## Remaining external gates

- Real browser Auth UI/device-matrix qualification and independent
  security/client review (upstream S3-05). The API now returns an absolute
  `{publicBase}/auth/device` URI and approval consent details; the CLI does not
  invent an approval page or a refresh endpoint.
- C5 has no published playlist/MQL/state endpoints; C7 remains source-only.
- The disposable C3 automation credential still cannot self-revoke; use C4 login
  for a self-revocable credential.

## Unsupported / outside the verified slice

Streaming/downloads, play-event reporting through the CLI, non-admin MQS routes,
playlists/MQL and server-backed migration apply are outside C3/C6. C6 covers all
62 published admin/reporting operations; see [C6-ADMIN](C6-ADMIN.md).
