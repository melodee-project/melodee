# Verification evidence

Status: final candidate on the owner host, 2026-11-30, native API baseline
`v1.0.0`. This record separates implementation, automated verification and
real-resource qualification. The complete unfiltered gate passed; the disposable
live suite passed 45/45 checks.

## Environment

| Item | Value |
|---|---|
| Host | Linux 7.3.6-300.fc45.x86_64 x86_64 |
| Toolchain | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| Lock | `Cargo.lock` present and tracked; SHA-256 `33695b068b6129c1092e6a927a0b1984862abfb5fc6e3502beaffedda9f2fec3` |
| CLI version | `2026.11.0-rc.1` (CalVer; not a published release) |
| API contract | `1.0.0`, URL major 1, SHA-256 `98abbf13…2f34` |
| Gate | `python3 scripts/do-prechecks.py` (complete, unfiltered) |

## Automated test scope

**142 passed, 0 failed, 1 ignored** across nine targets:

| Target | Tests |
|---|---:|
| binary unit tests (`src/main.rs`) | 34 passed, 1 ignored |
| `tests/c3_mock.rs` | 15 |
| `tests/c5_mock.rs` | 18 |
| `tests/c6_mock.rs` | 17 |
| `tests/cli.rs` | 10 |
| `tests/cli_extra.rs` | 22 |
| `tests/formats.rs` | 7 |
| `tests/legacy_structural.rs` | 8 |
| `tests/legacy_verify.rs` | 11 |

The ignored test is the real `systemd-creds` round trip; it requires Linux
systemd-creds 256+ and is exercised by the live harness. No test was skipped or
weakened. No compiler warnings.

Coverage includes: config locking/duplicates/symlinks/secrets/bounds; liveness
MIME/fields/status/redirect/timeouts/body limits; URL/query encoding; terminal
control/bidi escaping; stable exit codes; C3 pagination/detail/favorite/error
paths; C4 device polling/denial/expiry/storage/refresh/logout; C5 MQL paths and
bounds, playlist occurrence/revision/import/export, listener facts/preferences,
history filters, canonical user-state digest, preview non-mutation, apply
confirmation, share token privacy, subscriptions; C6 report/CSV/SSE/confirmation/
scope-capability/dispatch/artwork/inventory/coverage; local playlist/concert/MQL
drafts; C2A archive structure; C2B schema-1 verification.

## Complete gate (literal)

```text
$ python3 scripts/do-prechecks.py
PASS docs: required docs and relative links present
PASS openapi: pinned OpenAPI 3.1 contract version/major/sha/operations valid
PASS generated: generated 183-operation catalog matches the pinned contract
PASS fixtures: six synthetic fixtures parsed; repeat/quote/cover/MQL/liveness invariants checked (Python only)
PASS python-syntax: 7 Python script(s) parse
PASS hygiene: no obvious real export, database, private key or live .env artifacts (not a full secret scan)
PASS lockfile: Cargo.lock present; locked Cargo steps check consistency
PASS version: CalVer, Cargo package/lock and release metadata agree; API contract declared separately
PASS metadata: locked metadata resolves
PASS toolchain: exit 0, 0 warning(s); exit 0, 0 warning(s)
PASS fmt: exit 0, 0 warning(s)
PASS clippy: exit 0, 0 warning(s)
PASS build: exit 0, 0 warning(s)
PASS test: exit 0, 0 warning(s)
PASS packaging: deterministic Linux x86_64 binary/source archives built and checksum-verified
PASS deny: exit 0, 4 recorded policy warning(s)
PASS advisories: no known advisories for resolved crates
17 checks: 17 passed, 0 failed, 0 skipped, 0 compiler warning(s); 7.06s
RESULT: PASS
```

The four `cargo deny` warnings are the reviewed duplicate transitive crates
`base64`, `getrandom`, `syn` and `windows-sys`; they are not failures and are
recorded by policy for review. No advisory is ignored.

## Disposable live qualification

`python3 scripts/c3/live.py --skip-upstream` against the exact `v1.0.0` tag:
**45/45 checks PASS**, including C3, C4 (device + loopback-SMTP magic link),
C5, all independently executable C6 operations, account security, refresh/logout,
revocation and authorization negatives. Full report:
[C3-LIVE-REPORT.json](C3-LIVE-REPORT.json). Details:
[C3-LIVE](C3-LIVE.md). This is synthetic-media/synthetic-state qualification, not
production or real-corpus qualification.

## Performance

`python3 scripts/c6-perf.py` (loopback fixture, three runs): 600,000-row streamed
server CSV, 14,777,797 bytes, 1.06 s median wall (1.06–1.07), 15,832–15,912 KiB
peak child RSS; five-run startup 0.0043–0.0051 s. Live suite: 280 CLI commands,
mean 0.23 s, max 0.82 s; API RSS about 35 MiB. See [C6-PERF.json](C6-PERF.json).

## Packaging

`SOURCE_DATE_EPOCH=0 ./scripts/package-release.sh` produced deterministic
archives; two independent runs compared byte-identical. `--check` verifies the
outer SHA-256, archive contents (`bin/melodee`, completions) and the packaged
binary executes `--version` and `version -o json`. The x86_64 artifact is
qualified on this host; the ARM64 procedure and limitation are in
[C7-RELEASE](C7-RELEASE.md). Nothing is signed or published.

## Scope of the verdict

A passing gate and disposable live suite are **not** production readiness. Real
browser Auth UI/device matrix, independent S3-05 security review, ARM64 runtime,
real-scale NAS/provider/review queues, named compatibility clients, real
historical import (S6-04) and production cutover (S6-05) remain external. No real
user export, credential, database or media volume was used.
