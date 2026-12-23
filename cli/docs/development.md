# Development

Use the pinned Rust toolchain and reviewed lockfile. Run `cargo fmt --all` to
format changes, then `python3 scripts/do-prechecks.py` from the root. The
unfiltered gate checks the vendored OpenAPI artifact and drift, required
docs/links, synthetic fixtures, Python syntax, repository hygiene, `Cargo.lock`,
locked metadata, the pinned toolchain, formatting, Clippy (warnings are errors),
locked build, locked tests, dependency licence/ban/source policy and RustSec
advisories. A missing tool, contract drift, lock mismatch, compiler warning or
advisory is a failure, not a pass.

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 scripts/check-openapi.py
make deny           # licences, bans, sources (offline)
make advisories     # RustSec (network + writable CARGO_HOME)
```

Test suites are split by packet: `tests/cli.rs` and `tests/cli_extra.rs` (config,
output, liveness), `tests/c3_mock.rs` (typed C3 transport/commands against a
controlled loopback server), `tests/c6_mock.rs` (reports/CSV/SSE, confirmation,
scope/capability mapping, generic operation dispatch and coverage), binary unit
tests (contract, client, device flow, credential store and local formats), `tests/formats.rs` (local drafts/MQL),
`tests/legacy_structural.rs` (C2A), and `tests/legacy_verify.rs` (C2B). Shared
synthetic HTTP/ZIP/schema-1 builders live in `tests/common/mod.rs`. Ordinary
tests require no PostgreSQL, production API, real export or credential material.

## Contract pinning

The authoritative OpenAPI 3.1 artifact is vendored at
`contracts/openapi/v1/openapi.json`, pinned to the `1.17.0` contract
(SHA-256 `62b9fa6e141eb48f19d6a8a4fe965560a818d994f2c974c25568057bd1247362`, 1,001,077 bytes; 267 paths / 328 operations / 159
administrative operations / 444 schemas) and matching
`api/openapi/v1/PROVENANCE.json`. The distribution manifest records the release
state; production qualification remains a separate owner-authorized gate. Do not
hand-edit it.

The generated operation catalog is checked by
`python3 scripts/generate-openapi-client.py --check`.
`scripts/check-openapi.py` fails on digest/version/major/namespace/operation
drift and on scope/report/artwork contract regressions; `src/contract.rs` embeds
the same version/digest expectations, and its display test keeps
`melodee --version` aligned with the pin. `scripts/openapi-diff.py --api-dir
../melodee-api --from REV --to REV ...` produces the deterministic structural
delta used in evidence.

The `1.17.0` release contract supersedes the earlier development-era `1.6.x`
pins, the `v1.0.0` remediation baseline and the intervening releases; the client
never selects the numerically highest contract version. Public-share pagination uses opaque composite string cursors,
and a metadata open starts a bounded playback-authorization window reported as
`playbackExpiresAtMillis`. A refresh must update the artifact, both
expectations, `contracts/openapi/README.md`, `contracts/api-v1.observed.md`, the
generated operation/scope catalog, and rerun unit + live tests. See
[contract boundary](../contracts/README.md) and
[ADR-0029](../../design/ADR/0029-openapi-client.md).

## Real-service C3/C4/C5/C6 qualification

The live harness is separate from the fast gate and never uses production:

```bash
python3 scripts/c3/live.py
# faster iteration without the four upstream server tests:
python3 scripts/c3/live.py --skip-upstream
# bounded 600K-row CSV resource check:
python3 scripts/c6-perf.py
```

It checks out the pinned API revision (`HEAD` by default; `--api-ref` can name
another committed ref for development), verifies the artifact digest against the
CLI pin, builds the real API and helper, creates an isolated PostgreSQL
cluster, two temporary Storage Volumes and synthetic media, starts the API with the
documented disposable test credential, drives the compiled CLI over HTTP only,
approves a device login with an upstream-issued recent test session, checks
encrypted per-profile storage/read-scope denial/denial/interruption/replay and
self-revocation, logs in through a loopback SMTP magic-link flow to obtain an
interactive native session, exercises MQL, static/dynamic/concert playlists and
repeated occurrences, listener facts/preferences/genres/autoplay, history and
statistics, digest-verified user-state export/preview/apply/unresolved references,
public sharing, notifications, automation/compatibility credentials, session
refresh/logout, reports/CSV/jobs/SSE/retry/schedule-retirement, native ingest and
normalize enqueue, two-volume storage moves, catalog admin/review evidence,
account lifecycle and capability/session administration, raw artwork
upload/variants/ETag and provider artwork/circuit behavior, checks the
scope-versus-capability distinction, runs upstream concurrency/crash/reporting
tests, measures resources,
writes `design/evidence/C3-LIVE-REPORT.json`, and cleans up. It requires `ffmpeg`,
`ffprobe`, `fpcalc`, PostgreSQL server binaries, `git` and a Cargo registry
cache/network. A missing prerequisite is a failure, not a skip. Tokens are never
printed or written to the report. The recorded report used the `v1.0.0`
baseline; re-qualification against the 1.17.0 pin is pending. See
[C3 live harness](../design/evidence/C3-LIVE.md).

## Real schema-1 qualification

The C2B verifier may be exercised read-only against the owner's authoritative
archive; never copy it into the repository or paste its contents into logs. Run:

```bash
/usr/bin/time -v melodee legacy verify /private/legacy-user-state.zip -o json > /tmp/report.json
```

Record only the exit code, aggregate counts and peak RSS. The report contains no
titles, IDs, usernames, emails or credential values. Never commit the archive, a
`.zip` fixture or `users.ndjson`; tests build synthetic packages at runtime. See
[C2B evidence](../design/evidence/C2B-LEGACY.md).
