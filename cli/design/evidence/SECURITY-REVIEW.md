# Starter security and bounds review

Scope: the local candidate at gate time. This is an engineering review, not an
independent security audit. It covers configuration, liveness transport, local
draft parsing, legacy archive inspection, terminal output and secret handling.

## Reviewed bounds

| Surface | Bound |
|---|---|
| Config file | 256 KiB; at most 100 profiles; names 1–64 ASCII `[A-Za-z0-9_-]`; unknown fields rejected |
| Health response | 64 KiB; connect timeout ≤5 s and total timeout 1–120 s; no redirects; no retries |
| Local playlists/concerts | 8 MiB; 50,000 entries; per-field character limits; unknown fields rejected |
| MQL inspection | 256 KiB; wrapper ≤64 KiB query; no execution |
| Legacy file | 32 MiB archive/JSON; 64 MiB total expanded; 1 MiB NDJSON row; 250,000 rows/member |
| Legacy members | `manifest.json` + 12 fixed names only; one optional root directory; ≤14 ZIP entries |

## Findings and dispositions

1. **The real schema-1 export could not be inspected.** The authoritative archive
   wraps members in `legacy-user-state/`; the starter accepted only flat names
   and rejected the real package. Fixed by a shared package reader that accepts
   flat or exactly one safe root, and by rejecting mixed/nested layouts.
2. **The `zip` crate silently collapses duplicate member names.** A duplicate
   could bypass path/name checks because only one entry survived its name index.
   Fixed by scanning the ZIP central directory before handing bytes to the crate;
   duplicate, malformed and ZIP64 archives are rejected explicitly.
3. **Archive member type checks were incomplete.** Files with no UNIX type bits
   were rejected even though they are normal ZIP output, while symlink detection
   depended on a check the `zip` writer cannot even create. Corrected to accept
   absent/regular type bits and reject directories except the single root
   directory, symlinks and other special types.
4. **Archive paths.** Absolute paths, `..`/`.` components, backslashes, drive
   letters, NUL/control bytes, empty or over-long names, duplicate canonical
   names and unknown members are rejected. No extraction is performed.
5. **Declared-size trust.** Each member is read with a `take(declared + 1)` limit
   and must match the declared size; total and per-member expansion limits are
   enforced. A lying header becomes a size error, not an over-read.
6. **Memory.** The archive is read once into a 32 MiB-bounded buffer for central
   directory validation, then one member at a time is parsed. Measured peak RSS
   on the authoritative 306,730-byte archive: 12.6–13.0 MiB (`verify`) and
   12.1–12.4 MiB (`inspect`) across repeated runs.
7. **Manifest schema.** Strict `deny_unknown_fields`; exactly 12 checksums and
   counts; SHA-256 hex; UTC timestamp. Failures are generic and never echo the
   offending value.
8. **Credential quarantine.** User credentials are parsed only to validate shape
   and are never serialized, logged, or imported. Reports state
   `credentials_imported: false` and `roles_imported: false`; account rows are
   reduced to aggregate counts.
9. **Error and terminal hygiene.** Errors contain fixed codes and messages or
   line/column positions only; source values are not echoed. Table output escapes
   control and bidi characters; JSON uses the serializer; CSV uses the CSV
   writer. Tests assert that sentinel values do not appear on stdout or stderr.
10. **No secret-bearing configuration.** Profiles contain URL and `allow_http`
    only; unknown fields (including a `token` field) are rejected. URLs with
    userinfo, query, fragment, non-HTTP schemes or control characters are
    rejected; non-loopback HTTP needs explicit opt-in; TLS verification is never
    disabled.
11. **Config writes.** Staged temp file + rename, adjacent cooperative lock,
    duplicate add leaves the file byte-identical. Hostile concurrent filesystem
    replacement is explicitly outside starter scope and documented.
12. **ZIP dependency advisories.** The gate's RustSec check found
    RUSTSEC-2026-0547/0548 in `zip 2.6.1`. Upgraded to `zip 9.9.0`; no advisory
    is ignored and the tests were re-run against the new crate.

## Residual risks and limits

- The manifest is unsigned; a malicious package can recompute checksums.
- Seven members have no observed row schema and fail closed when non-empty.
- The legacy file hash semantics are unknown; no provider or canonical identity
  claim is made from it.
- Terminal escaping is tested for C0/C1 controls, DEL and bidi overrides, not for
  every possible Unicode confusable.
- The dependency advisory check needs a writable advisory database and network;
  the final gate records `advisories ok` with no ignored advisory.
- C3 completed disposable-token live qualification. C4 device authentication and
  Linux OS credential storage are implemented and live-qualified; browser Auth UI
  approval, non-Linux storage, refresh and independent security review remain
  open.

## C3 secured-client review

- **Contract:** exact OpenAPI artifact pinned by commit/SHA-256; gate drift
  check; runtime major/version check; server OpenAPI bytes compared in the live
  suite. Unknown response fields are ignored; required fields are enforced.
- **Credential input:** `MELODEE_AUTOMATION_TOKEN` or a regular, non-symlink
  `--token-file`; file mode must be 0600 on Unix; the two sources are mutually
  exclusive; a token value is never a CLI argument, config field, URL, output,
  log or fixture. `Token` has a redacted `Debug`.
- **Transport:** bearer only to loopback or HTTPS; non-loopback HTTP is refused
  even with `--allow-http`; redirects are not followed; TLS verification is never
  disabled; bounded timeout and JSON/error body limits; no retries of mutations.
- **Errors:** server machine code, HTTP status and `X-Request-Id` are preserved;
  messages are length/control-bounded; tokens are not echoed.
- **Pagination:** limit validated against the negotiated `maxPageSize`; opaque
  cursor bounded; no unbounded traversal.
- **Output:** typed JSON; table escapes controls/bidi; CSV is a diagnostic
  projection, not a lossless export.
- **Live harness:** generates fresh 64-hex credentials per run, passes them only
  through the child process environment, never prints/writes them, uses a
  disposable database/volume/account, and removes processes/data in a `finally`
  cleanup. The committed report contains no token or database URL.
- **Residual:** the C3 test credential cannot self-revoke; C4 device credentials
  use the published self-revoke endpoint. The membership-track schema is now the
  corrected upstream `TrackRef`.

## C4 native authentication review

- **Protocol:** the published device grant, automation self-revoke, native
  magic-link confirmation, bootstrap, refresh, session logout and account
  management operations are used. No password, OAuth server, invented token
  issuance endpoint or approval page is invented. The registered public client
  id is not a secret; no client secret is embedded.
- **Two credential families:** the device grant issues a scoped 30-day automation
  credential and is **not refreshable**. A separate native magic-link/bootstrap
  path issues an interactive session with `rotateAtMillis`; refresh is implemented
  only for that family, with one bounded retry after a 401.
- **Scopes:** the eight published `AutomationScope` values; the device default is
  least-privilege `catalog.read`; granted scopes must be a subset of those
  requested. Interactive sessions are not scope-limited but remain capability-
  and route-authorized by the API.
- **Polling:** server interval obeyed; `slow_down` increases the wait; pending,
  denial and expiry are distinct; at most three consecutive transport failures;
  a lost response followed by expiry warns rather than claiming success. No token
  is printed, including in errors.
- **Storage:** Linux user-scoped `systemd-creds` 256+ with no plaintext fallback;
  private 0700 directory, 0600 ciphertext, regular non-symlink file, bounded size;
  profile+server key and metadata validation prevent cross-server reuse; expired
  credentials are rejected; credential schema 2 records family, account and
  rotation/absolute deadlines (schema 1 remains readable). The token is never in
  TOML, args, logs or reports. The device token response has no account id, so
  status reports it unavailable; the interactive session reports its account.
- **Refresh/replay:** session rotation is single-use. The CLI persists the rotated
  credential before use; a failed persist is reported as re-authentication
  required. A 401 triggers at most one refresh and one retry; the refresh endpoint
  is never used for automation credentials.
- **Logout:** remote self-revoke is attempted before local removal. Network/5xx
  failure retains the local credential and returns an explicit error;
  `--local-only` is explicit; 401/404 is reported as already-invalid. The command
  refuses explicit environment/file token sources so it cannot silently revoke an
  unrelated automation credential.
- **Input/output:** login instructions use terminal escaping for the server user
  code/relative URI; JSON never contains the token; verification URI is displayed
  as supplied and is not fetched.
- **Live:** device approval uses an upstream-issued recent durable test session
  against a disposable API; the interactive path uses a loopback SMTP sink and the
  CLI stdin confirmation. No production browser session, real account or real
  media is used. The browser Auth UI gap is documented, not simulated as browser
  qualification.

## C5/C7 security additions

- **One-time secrets:** share tokens, automation tokens, compatibility secrets and
  magic-link/bootstrap codes are never printed. Share/automation/compatibility
  secrets go only to a private `--out` file (0600); share tokens are read from a
  private `--token-file`; magic-link tokens are read from stdin or a 0600 file.
  Process arguments never carry a credential or share token.
- **No plaintext migration data:** `state inspect` validates local documents and
  digests; preview is non-mutating; apply requires `--yes` and a revision. Tests
  use synthetic documents only. The owner's real archive is never applied.
- **Output hygiene:** tables escape control/bidi characters; JSON uses the
  serializer; CSV uses the CSV writer; streamed CSV/SSE/public bytes are not
  buffered into memory.
- **Supply chain:** reviewed `Cargo.lock`, `--locked` builds, `cargo deny`
  licences/bans/sources/advisories, deterministic archives with SHA-256, no
  plaintext credential fallback, no TLS bypass, no signing key in the repository.
- **Release:** artifacts are built/packaged but not signed or published; the
  metadata records that state. ARM64 is not runtime-qualified here.
