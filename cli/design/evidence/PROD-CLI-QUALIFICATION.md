# PROD-16/17/18 CLI qualification evidence

Date: 2026-12-02. Candidate: this working tree (CLI CalVer `2026.11.0-rc.1`,
API contract `1.1.0`, artifact SHA-256 `f31cca80…a28d`). Synthetic fixtures only;
no production credentials, real library, NAS or published release.

## Latest 1.1.0 corrective run (2026-12-02)

- `python3 scripts/c3/live.py --api-ref HEAD --skip-upstream` against a clean
  export commit derived from this working tree: **PASS, 45/45 checks**, API
  contract 1.1.0, SHA-256 `f31cca80…a28d`. Report:
  [C3-LIVE-REPORT-1.1.0.json](C3-LIVE-REPORT-1.1.0.json).
- The packaged container image was executed against a real disposable API with
  an automation credential: `server status` negotiated 1.1.0 with the pinned
  digest, `track list` returned a schema-valid page, and a favorite write with a
  `catalog.read` token returned a 403 `forbidden` with a request id. See
  [PACKAGED-CLI-E2E.md](PACKAGED-CLI-E2E.md).
- Live interactive login, device grants, refresh, logout, credential storage,
  CA handling, export/preview/apply, MQL, playlists, admin and SSE are included
  in the 45-check report. Hosted image publication remains external.

## PROD-16 — secure credential storage

| Check | Command | Literal result |
|---|---|---|
| Native store preflight (real encrypt/decrypt round trip) | `cargo test --locked --bin melodee credentials::tests::systemd_store_preflight -- --ignored` | `1 passed; 0 failed` (host `systemd 262`, backend `systemd-creds/user`) |
| Missing backend is diagnosed before a device code | `cargo test --locked --bin melodee device::tests::missing_credential_backend_is_diagnosed_before_collecting_a_device_code` | `1 passed; 0 failed`; `start_device` calls = 0 |
| Actual binary, no `systemd-creds` on `PATH` | `PATH=/nonexistent XDG_STATE_HOME=<tmp> melodee --server http://127.0.0.1:9 -o json auth login` | exit `3`, `CONFIG_ERROR` on stderr, message names `systemd-creds` and "not installed"; no credential directory created |
| Packaged Debian runtime layer (`debian:bookworm-slim`, no systemd), new binary | `docker run --rm --network none -v target/debug/melodee:… debian:bookworm-slim … auth login` | exit `3`; `CONFIG_ERROR: interactive credential storage requires Linux systemd-creds 256+; it is not installed…` before any network request |
| Automation token via the same packaged runtime layer against the real API | `docker run --rm --network host --token-file /workspace/token … search "Journey Artist"` | exit `0`, JSON result; the 64-hex token did not appear in stdout or stderr |

`melodee doctor` now reports
`credential_store.{backend,available,detail,plaintext_fallback}` without a token;
against the real API it reported `available: true`, `backend: systemd-creds/user`.
No plaintext fallback exists; the container is documented as automation-only and
the native Linux binary is the interactive path.

## PROD-17 — private CA trust in the launcher

Generated a disposable CA, a `localhost`/`127.0.0.1` certificate and a wrong
hostname certificate with `openssl`, then served `/healthz` from a local Python
TLS endpoint. Actual CLI invocations:

| Case | Command shape | Result |
|---|---|---|
| Trusted CA + matching hostname | `melodee --server https://localhost:58443 --ca-file ca.pem status` | exit `0`, JSON liveness |
| Trusted CA + wrong hostname | `--ca-file ca.pem --server https://localhost:58444` | exit `6`, `TRANSPORT_ERROR` (TLS hostname validation still on) |
| Wrong CA | `--ca-file other-ca.pem` | exit `6`, `TRANSPORT_ERROR` |
| No CA | no flag, no env | exit `6`, `TRANSPORT_ERROR` |
| Env alias | `MELODEE_CA_FILE=ca.pem … status` | exit `0` |
| Conventional env | `SSL_CERT_FILE=ca.pem … status` | exit `0` |

Launcher changes (`scripts/system.py`): `MELODEE_CA_FILE`/`MELODEE_CA_BUNDLE`
select one absolute, regular, non-symlink, non-group/world-writable PEM bundle
without private-key material; it is mounted read-only at
`/run/melodee-ca/ca.pem` and forwarded as `MELODEE_CA_FILE`. Unit tests
`test_cli_ca_bundle_is_validated_before_launch` and
`test_cli_launch_mounts_the_ca_bundle_read_only` pass. No insecure flag or
verification-disabling setting exists; a source-level test pins their absence.

## PROD-18 — commands against the real API and packaged runtime

Disposable PostgreSQL + real `melodee-api` binary on loopback HTTP, seeded with a
synthetic account and a scoped automation token (`catalog.read`, `listener.read`,
`listener.write`, `operations.read`, `providers.read`) plus `admin_jobs` and
`admin_providers` capabilities. The installed candidate CLI (`target/debug/melodee`)
ran the documented commands:

| Command | Result |
|---|---|
| `server status -o json` | exit 0; liveness ok, negotiated OpenAPI `1.0.1`, ETag `"openapi-1.0.1"`, pinned SHA matches |
| `doctor -o json` | exit 0; `authentication_verified=true`, `openapi_negotiated=true`, credential store available |
| `capabilities -o json` | exit 0; advertises `listener_automation_scopes`/`provider_automation_scopes` |
| `search "Journey Artist"` | exit 0; Artist returned |
| `artist list`, `release list`, `track list` | exit 0 each |
| `release show`, `track show` | exit 0 each |
| `playlist list` (`listener.read`) | exit 0 |
| `playlist create` (`listener.write`) | exit 0 |
| `playlist add-entry` twice with the same Track | exit 0 each; `playlist show` returned both occurrences in order (`entryCount: 2`) |
| `state export --out …` + `state inspect …` (`listener.read`) | exit 0; digest verified |
| `admin jobs list` (`operations.read` + `admin_jobs`) | exit 0 |
| `admin providers circuits` (`providers.read` + `admin_providers`) | exit 0 |
| `admin reports catalog` without `reporting.read` | exit 6, `SCOPE_REQUIRED` / HTTP 403 (predictable denial) |
| Unknown or expired token | exit 6, `AUTH_ERROR` / `unauthenticated` / HTTP 401 |
| `auth login` device start | device code and verification URI printed; process still polling at the 6 s bound (approval/expiry completion is device-qualified) |

Scope-mapping defect fixed: the generated operation catalog used
`operations.read|write` for provider circuits, omitted `/api/v1/admin/jobs` and
advertised listener-owned state as interactive-only. It now mirrors the API
table: `providers.read|write`, `operations.read` for the job collection,
`listener.read|write` for playlists/MQL/history/notifications/shares/user-state.
The contract re-pin was completed for the already-committed 160-path/184-operation
artifact (`bb0e2189…c09`, 443,615 bytes), and `admin coverage`/`capabilities` no
longer advertise unsupported authority. An incompatible server major still fails
(`c3_mock::missing_token_invalid_json_and_wrong_major_fail_actionably`).

Gate before the contract expansion (`bb0e2189…c09`, 160/184/76): `python3
cli/scripts/do-prechecks.py` → `17 checks: 17 passed, 0 failed, 0 skipped, 0
compiler warning(s); 7.94s`, `RESULT: PASS`.

### Contract expansion: new command coverage

The authoritative artifact is `ac886a26…` (174 paths / 199 operations / 89
administrative operations / 245 schemas, 505,260 bytes). The mechanical pins were
updated to it (`cli/src/contract.rs`, `scripts/check-openapi.py`,
`release/metadata.json`, `scripts/c3/live.py`, contract docs and count
assertions), and `python3 scripts/contracts.py check` reports every consumer
vendors the exact bytes.

The 13 newly published administrative operations now have real named commands
(no generic `admin api` fallback):

```
listAdminAccountInvitations       admin accounts invitations ...
createAdminAccountInvitation      admin accounts invite ... --out FILE --yes
cancelAdminAccountInvitation      admin accounts cancel-invitation ID --yes
adminUpdateArtist                 admin catalog artist update ID --revision N ... --yes
adminUpdateRelease                admin catalog release update ID --revision N ... --yes
adminUpdateTrack                  admin catalog track update ID --revision N --title ... --yes
adminReplaceTrackCredits          admin catalog track credits ID --revision N --credits-file FILE --yes
getAdminEditingVocabulary         admin catalog vocabulary
adminListMerges                   admin catalog merges ...
adminGetMerge                     admin catalog merge-show ID
adminListOwnerArtworks            admin artwork owners ...
adminGetOwnerArtwork              admin artwork owner-show ID
adminGetStorageAsset              admin storage asset ID
```

Non-administrative additions: `artist show ID` (`getArtist`) and `auth
accept-invitation --invitation-token-file FILE` (`acceptAccountInvitation`),
which stores the issued rotating session in the OS credential store.

Positive/negative coverage: `new_admin_edit_commands_send_published_bodies`
(confirmation-before-request, PUT paths/bodies), `new_admin_read_commands_use_
published_paths_and_queries`, `account_invitation_commands_cover_the_lifecycle_
without_leaking_the_token` (private 0600 `--out` file; token absent from
stdout/stderr), `new_admin_edit_denials_keep_scope_and_capability_codes`
(`SCOPE_REQUIRED`/`CAPABILITY_REQUIRED`), `artist_show_uses_the_published_detail_
path_and_page_parameters`, and `invitation_acceptance_stores_a_rotating_session_
without_printing_the_bearer`. `cli/design/C6-COVERAGE.md` is regenerated with 89
rows.

Current gate:

```
17 checks: 17 passed, 0 failed, 0 skipped, 0 compiler warning(s); RESULT: PASS
```

## Remaining qualification

- Exact pinned CLI image build/run was not rebuilt here; the credential-backend
  and automation-token checks used the same `debian:bookworm-slim` runtime layer
  with the candidate binary. A release-pinned image run remains image-qualified.
- Device-grant approval completion, renewal/reauthorization against a browser
  session, and magic-link delivery against a real SMTP account remain
  device/environment-qualified.
- macOS/Windows/musl and ARM64 credential backends are not claimed; the supported
  interactive profile is Linux `x86_64` GNU with `systemd-creds` 256+.
