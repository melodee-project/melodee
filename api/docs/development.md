# Developing the Melodee API

Status: **1.17.0 release candidate.** This guide documents commands and
behavior that were executed and verified in this repository. The API implements
the canonical Catalog, the secured native API v1, media inspection/normalization
and storage publication, CMA/MQS ingestion, durable jobs and the worker runtime,
native authentication and sessions, listener state, playlists and MQL, reporting,
notifications, compatibility adapters, administrative surfaces, and a local
container deployment candidate. Its image publication and lock pin are pending
for this release, the service is **not production-qualified** and the OpenAPI
artifact itself is not published. The authoritative surface is
[`openapi/v1/openapi.json`](../openapi/v1/openapi.json) — 267 paths / 328
operations / 159 administrative operations / 444 schemas — and
[`PROVENANCE.json`](../openapi/v1/PROVENANCE.json) records the candidate state.
No command below is evidence of publication or production qualification.

The design baseline lives in [`design/`](../design/SPEC.md); this file is
the user/contributor guide for building and testing the service.

## 1. Toolchain

The toolchain is pinned in [`rust-toolchain.toml`](../rust-toolchain.toml) so a
local build, a CI build and a colleague's build use the same compiler.

| Item | Value |
|---|---|
| Rust | 1.100.1 (`clippy`, `rustfmt` components) |
| Edition | 2024 |
| Declared `rust-version` | 1.100 |
| Verified platform | Fedora 45, x86_64, kernel 7.3.6 |

Rustup installs the pinned toolchain on first use inside the repository:

```bash
rustup show active-toolchain   # 1.100.1-x86_64-unknown-linux-gnu (overridden by rust-toolchain.toml)
```

Older toolchains are not supported yet: the declared minimum equals the pinned
release, and no CI job proves an older compiler. Do not claim a wider MSRV until
a job builds one.

Required media tooling for the full gate (the media and ingestion suites use
generated audio only):

```bash
# Fedora
sudo dnf install ffmpeg libchromaprint-tools
# Debian/Ubuntu
sudo apt-get install ffmpeg libchromaprint-tools
```

`ffprobe` and `ffmpeg` provide inspection, decode verification and
normalization; `fpcalc` (Chromaprint) provides audio fingerprint evidence. The
gate fails rather than skipping the suite when they are absent.

Optional tools, used by the heavier `make` targets:

```bash
cargo install cargo-nextest --locked   # faster test runner; `make` falls back to `cargo test`
cargo install cargo-deny --locked      # dependency/license policy
pipx install ruff                      # lints scripts/ (`python-lint`); SKIP without it
```

`make` targets fall back to `cargo test` when `cargo-nextest` is absent, so a
plain Rust install can still build and test.

## 2. Build and run

```bash
cargo build --all-targets     # debug build of library, binary and tests
make build-release            # release binary at target/release/melodee-api
make run                      # run on the configured address
```

The binary reads its settings from the environment and does not parse `.env`
files. Copy the documented values into your shell instead:

```bash
set -a; . ./.env.example; set +a
make run
```

Verified on 2026-11-29:

```console
$ MELODEE_HTTP_BIND=127.0.0.1:18083 ./target/debug/melodee-api &
$ curl -sS http://127.0.0.1:18083/healthz
{"status":"ok","service":"melodee-api","version":"1.7.0"}
$ kill -TERM <pid>     # exit code 0; logs "termination signal received" then "shutdown complete"
```

### Configuration

| Variable | Default | Meaning |
|---|---|---|
| `MELODEE_HTTP_BIND` | `127.0.0.1:8080` | HTTP listen address (`host:port`). Loopback by default. |
| `MELODEE_LOG_FILTER` | `info` | `tracing` filter directives. Use `melodee_api=debug,info` while diagnosing; the default keeps access, job-lifecycle and failure logs. |
| `MELODEE_LOG_FORMAT` | `text` | `text` for a terminal, `json` for collected logs. |
| `MELODEE_DATABASE_URL` | unset | Optional PostgreSQL URL. When set, the process connects before binding and enables `/api/v1/...` over that database and its mounted volumes. Secret-bearing; debug output is redacted. |

Precedence is: environment value, then the default. There is no configuration
file and no runtime-mutable settings layer yet, so no effective value can come
from two places. A blank value is a startup error rather than a silent default:

```console
$ MELODEE_HTTP_BIND= ./target/debug/melodee-api
melodee-api: configuration error: MELODEE_HTTP_BIND is set but empty; unset it to use the default
```

`MELODEE_DATABASE_URL` is the first secret-bearing setting. Its type prints
`DatabaseUrl(<redacted>)` in debug output, so startup logs and test failures do
not leak credentials. A configured but unreachable database is a startup error;
an unmounted Storage Volume is only skipped, making its assets unavailable (no
local fallback).

Request logs carry a reusable `request_id` and a `http_request` span. Job
lifecycle lines (`job claimed`, `job finished`) include `kind`, `attempt`,
`state`, `reason`, `terminal_failure` and `elapsed_ms`; ingest summaries add
`source`, `tracks` and `reviews`. The operational troubleshooting guide
(`../../docs/operations.md`) lists the fields and example commands.

### Endpoints

Liveness is always public:

```console
$ curl -s http://127.0.0.1:8080/healthz
{"status":"ok","service":"melodee-api","version":"1.7.0"}
```

Liveness means the process can serve requests. `GET /readyz` reports the configured
dependencies: PostgreSQL must answer and a writable Storage Volume must be mounted.
It answers `503` with `not_ready` until both are available; it is never a restart
signal. Unknown paths answer `404` and an unsupported method answers `405` by
default.

`version` is the compiled contract version (`1.17.0` for the current release
candidate; `1.0.0` was the first official baseline). Root `VERSION` is the
authoritative release version; the design
baseline identity (`0.2.0`) remains recorded in the design package and the
`design-v0.2.0` tag. See [API versioning](api-versioning.md) and
[ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

## 3. Database suite

PostgreSQL is **not** required to build the service or run the default tests. The
Catalog schema is exercised by a separate suite against a throwaway server:

```bash
make test-database     # start a disposable cluster, run tests/database.rs, stop it
make test-ingest       # same harness for the end-to-end ingestion suite
make db-evidence       # same cluster: relation sizes + EXPLAIN plans, written to design/evidence/
```

`make test-database` creates a cluster under a temporary directory using
`initdb`, listens on a unix socket only, creates the `melodee_test_root`
database, applies the embedded migrations and drops everything afterwards. It
requires the PostgreSQL server binaries (`initdb`, `pg_ctl`, `createdb`, `psql`)
when it creates a local cluster; on Fedora that is `postgresql-server`. When
`MELODEE_TEST_DATABASE_URL` is supplied, the script uses that server instead and
does not require local `initdb`.

The harness exports `MELODEE_TEST_DATABASE_URL` only to its own child process; a
Make recipe cannot modify the environment of the shell that invoked `make`.
After the target exits, the temporary cluster is gone, so the variable would be
stale anyway. To run commands manually with the disposable URL, open a scoped
shell:

```bash
make db-shell           # starts a cluster and opens bash with the URL exported
echo "$MELODEE_TEST_DATABASE_URL"
cargo nextest run --test database
exit                    # cluster is torn down
```

To use an already-running disposable server instead, export the URL in your
shell before invoking the target; its database name must start with
`melodee_test`.

Rules that the harness enforces:

* the suite and the footprint script refuse any database whose name does not
  start with `melodee_test`, so a mistyped URL cannot drop a real database;
* `MELODEE_TEST_DATABASE_URL` may point at an already running *disposable*
  server instead of starting a local cluster;
* `python3 scripts/do-prechecks.py` reports `suite:database` as an explicit
  coverage gap when that variable is unset. It never reports the suite as passed
  without running it;
* the service connects to PostgreSQL when `MELODEE_DATABASE_URL` is set;
  `GET /readyz` reports database and writable-storage readiness and startup
  requires a reachable database in that configuration.

Migrations are forward-only and embedded in the binary. The repository owns the
runner (`src/store/migrate.rs`) because the driver's ledger stores a `BYTEA`
checksum, and no Melodee database may contain binary columns. An applied
migration whose text changes is rejected: add a new migration instead.

Migration files are `NNNN_description.sql`: a zero-padded four-digit version,
applied in ascending order, and a new migration takes the next integer after
the highest existing file. Identifiers `0063`–`0069` were never allocated: they
were already absent when `0062` and `0070` landed in the same commit
(`76ca89d`, 2026-12-01), and no migration file has been deleted in this
repository's history. The gap is permanent. Do not fill it or reuse an
identifier: the recorded version number is what tells an existing database
whether a file has already run.

### Native API v1

With `MELODEE_DATABASE_URL` set, the process serves the authoritative 234 paths /
287 operations in [`openapi/v1/openapi.json`](../openapi/v1/openapi.json). The
table below is deliberately a **subset** of that artifact, showing the
foundational routes; the artifact (or the served `GET /api/v1/openapi.json`) is
the authoritative inventory, and `PROVENANCE.json` records its digest and counts.
These native routes require `Authorization: Bearer <opaque session token>` or the
browser session cookie; the two compatibility rows below use their protocol
credentials instead.

| Route | Behavior |
|---|---|
| `GET /api/v1/capabilities` | API version, auth scheme, page bound, stream validator and play-policy revision |
| `GET /api/v1/artists`, `/releases`, `/tracks` | Bounded keyset-paginated browse |
| `GET /api/v1/releases/{id}` | Release with ordered memberships and a bounded alias view |
| `GET /api/v1/tracks/{id}` | Track, preferred asset revision and explicit stream URL |
| `GET /api/v1/search?q=&type=` | Bounded Artist/Release/Track search with complete per-type match totals independent of the page |
| `GET /api/v1/favorites` | Account-scoped favorite Tracks |
| `GET|PUT|DELETE /api/v1/tracks/{id}/favorite` | Idempotent account-scoped favorite state |
| `GET /api/v1/tracks/{id}/stream[?asset=]` | Direct bytes with `Range`, `ETag`, `If-None-Match`, `If-Range`; explicit asset keeps an active playback on its immutable revision. Serving bytes refreshes Now Playing presence but **never** creates a play |
| `POST /api/v1/plays` | Idempotent client play event; only this route creates a play |
| `GET /api/v1/admin/reviews?limit=&cursor=` | `admin_catalog` evidence queue with queue-wide `reasonCounts` and `openTotal` |
| `POST /api/v1/admin/reviews/bulk-delete` | Removes 1–100 open cases; by default also deletes a linked Track through the explicit cascade and reports affected Releases (ADR-0072) |
| `POST /api/v1/admin/artists/{id}/merge/preview` | Read-only merge preview with title/year Release suggestions |
| `POST /api/v1/admin/artists/{id}/merge` | One-way audited Artist merge with explicit Release mapping; source is hard-deleted (ADR-0074) |
| `GET /api/v1/admin/artist-merges`, `/artist-merges/{id}` | Saved Artist merge reports |
| `GET /api/v1/admin/reports/releases/missing-artwork`, `/reports/artists/missing-artwork` | Cursor-paged missing-artwork evidence with JSON or CSV |
| `GET /api/v1/admin/configuration` | Redacted read-only effective configuration (ADR-0073) |
| `GET /api/v1/admin/doctor` | Bounded read-only System Doctor checks (ADR-0073) |
| `GET /rest/{operation}` | OpenSubsonic 1.16.1 adapter over the shared canonical services |
| `/System/*`, `/Users/*`, `/Items*`, `/Audio/*`, `/Sessions/Playing*`, `/Playlists*` | Music-only Jellyfin adapter over the same services |

Errors use `{"error":{"code","message","fields"?}}` and every response carries
`X-Request-Id`. Native authentication, session issuance and refresh, passkeys,
Google, magic links, recovery and browser cookie flows are implemented; see
[browser and native sessions](browser-sessions.md). The compatibility adapters
translate their protocol's names and response shapes but reuse the same
favorites, ratings, playlists, playback and media services; see
[Jellyfin compatibility](compatibility-jellyfin.md) and
[OpenSubsonic compatibility](compatibility-opensubsonic.md).

## 4. Pre-commit gate (run before every commit)

`scripts/do-prechecks.py` is the single authoritative quality gate. Commits are created on the
repository server, so this runs in your working copy first and its verdict is the evidence attached
to the change. It expects a dirty working tree; it reads the filesystem and never depends on what is
staged.

```bash
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py  # full gate, disposable DB
make prechecks                                              # same full gate
python3 scripts/do-prechecks.py                             # no DB env: DB suites are gaps
python3 scripts/do-prechecks.py --fast                      # quick subset, NOT the gate
python3 scripts/do-prechecks.py --list                      # what it checks, in order
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py -v
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py --json --report /tmp/prechecks.json
```

If you already have a disposable server, export `MELODEE_TEST_DATABASE_URL`
first and either invocation is a full gate. Without that variable, a bare
`python3 scripts/do-prechecks.py` honestly reports the database-backed suites as
coverage gaps rather than passing them.

Progress is streamed check by check, so a slow compile or advisory fetch visibly advances instead of
going silent:

```text
Running 21 checks. Progress is streamed below.

[ 8/20] RUN  clippy                   0.1s
[ 8/20] PASS clippy                   0.15s  no warnings on lib, bin or tests
[ 9/20] RUN  build
[ 9/20] PASS build                    0.11s  all targets build
[10/20] RUN  unit
[10/20] PASS unit                     0.19s  Summary [   0.006s] 10 tests run: 10 passed, 0 skipped
[11/20] RUN  doctests                 0.2s
```

On a terminal the current check is rewritten in place with elapsed seconds; in CI logs, piped output or
`--json` (where stdout must stay machine-readable) each check prints a `RUN` line followed by its
result, plus a heartbeat every 15 s while it is still working. `-v/--verbose` adds the child process
output, and a check that finishes before its first poll only prints its result line.

**Work is not complete until it exits 0 with zero failures.** The full contract for agents is in
[`AGENTS.md`](../AGENTS.md#definition-of-done--the-pre-commit-gate).

What it runs, in order: pinned-toolchain check, `Cargo.lock` consistency, `MANIFEST.sha256`
design-package integrity, relative documentation links, repository hygiene (no live `.env`, no
credential material), the database binary-object scan, `ruff` linting of the Python tooling,
`cargo fmt --check`, `clippy -D warnings`,
`cargo build --all-targets`, unit tests, doctests, every implemented `tests/*.rs` suite, and
`cargo deny` licences/bans/sources plus RustSec advisories.

| Exit code | Meaning |
|---|---|
| 0 | Every executed check passed. Gaps (skipped planned suites) are printed explicitly. |
| 1 | At least one check failed: fix it before committing or reporting completion. |
| 2 | The gate could not run (bad invocation, unknown `--only` name, wrong directory). |

Notes:

* `--fast` prints a non-gate verdict. It exists to shorten the edit loop only.
* Planned suites (`media`, `database`, `security`, `soak`) are reported as SKIP with the packet that
  owes them. SKIP is a coverage gap, never a pass.
* A *required* suite (`integration_http`, `contract_api`, `scale_smoke`) that disappears fails the
  gate; deleting tests is not a way to get green.
* `--allow-missing-tools` and `--allow-offline` downgrade a gap deliberately and visibly. Use them
  only when the gap is unavoidable, and record it.
* The gate never modifies tracked files; failures leave the working copy untouched.
* Measured on the reference machine: **2.4–2.6 s warm** for the full gate (21 checks), including
  compile time; `--fast` is ~0.9 s.

Measured full-gate output on 2026-11-29:

```text
21 checks: 17 passed, 0 failed, 4 skipped, 0 warnings   total 2.4s (compile time included)
Coverage gaps (not passes): suite:media, suite:database, suite:security, suite:soak
RESULT: PASS (with gaps)
```

## 5. Test suites

Ordinary unit testing must stay fast, deterministic and isolated from databases,
networks, media conversion and sleeps (decision D29, requirement ENG-02). Each
suite therefore has its own entry point.

| Command | Scope | External requirements | Warm wall time |
|---|---|---|---|
| `make test` | Unit tests: configuration and typed values (`--lib --bins`) | none | ~0.19 s |
| `make test-doctests` | Documentation examples | none | ~0.34 s |
| `make test-integration` | In-process HTTP routing, methods, state wiring | none | ~0.18 s |
| `make test-contract` | Serialized `/healthz` contract (`deny_unknown_fields`) | none | ~0.17 s |
| `make test-scale` | Bounded concurrency smoke: 2,000 requests, concurrency 8 | none | ~0.18 s (test body ~11 ms) |
| `make test-database` | Catalog schema, constraints, coordination, redirects, crash recovery, fingerprint evidence, binary-free review (`tests/database.rs`) | disposable PostgreSQL (started by the target) | ~0.7 s of test time |
| `make test-ingest` | End-to-end CMA/MQS ingestion, source discovery, review queue, concurrency, fingerprint and capture effect (`tests/ingest.rs`) | disposable PostgreSQL + `ffmpeg`/`ffprobe`/`fpcalc` | ~30 s (real tooling for 18 generated Track inputs) |
| `make test-media` | Inspection, normalization, publication and fingerprint evidence (`tests/media.rs`) | `ffmpeg`/`ffprobe`/`fpcalc` | ~1.8 s |
| `make test-local` | Unit + integration + contract + domain (nextest runs) | none | ~0.55 s |

Timings are from the reference machine in
[`design/S0-01-BOOTSTRAP.md`](../design/S0-01-BOOTSTRAP.md#5-verification-evidence)
and exclude compilation (fresh `target/` after a warm build). They are
observations on one machine, not budgets or guaranteed figures.

`make test-ingest` is the end-to-end integration suite; it uses a disposable
database and generated audio, never a development or production database.

`make test-scale` is a bounded smoke check that the request path does not block
or panic; it is **not** the 40,000-Track or 600,000-Track qualification of
requirement ENG-03. `make test-media` runs the deterministic inspection,
normalization, publication and fingerprint suite and fails rather than reporting
an empty pass.

## 6. Static checks and dependency policy

These run as part of the pre-commit gate; the individual targets stay available for focused work.

```bash
make check                     # rustfmt --check, clippy -D warnings, cargo check
make deny                      # licenses, bans, sources, RustSec advisories
make licenses                  # print resolved licenses for review evidence
```

* `cargo fmt --check`, `clippy --all-targets -D warnings` and `ruff check scripts/`
(`make python-lint`, config in `scripts/ruff.toml`) must pass.
* The license allowlist and other dependency rules live in
  [`deny.toml`](../deny.toml). Adding a dependency with a license outside that
  list requires a recorded decision in the S0-01 record — replace the crate if it
  cannot meet the policy.
* `Cargo.lock` is committed. Dependency updates are a reviewed change: update the
  lock file, re-run `make check`, `make test-local` and `make deny`, and refresh
  `design/evidence/s0-01-dependency-licenses.txt`.

## 7. Continuous integration

[`.github/workflows/api.yml`](../../.github/workflows/api.yml) runs the same gate as a local contributor —
`python3 scripts/do-prechecks.py --ci` — plus a release build. CI must not grow checks that the gate
does not run, or local and server-side results can disagree.

Actions are pinned to commit SHAs. **This workflow has not been executed on a
hosted runner for this packet** — it is authored and reviewed, not proven. Treat
the first green run as the evidence.

## 8. Repository layout

```text
Cargo.toml            workspace root; the API crate is library + thin binary
crates/melodee-domain/ pure Catalog domain contracts (no HTTP/async/DB deps)
migrations/           forward-only schema; embedded in the binary by the runner
src/store/            PostgreSQL access, migration runner, catalog read/write paths
rust-toolchain.toml   pinned compiler and components
deny.toml             dependency and license policy
src/lib.rs            crate documentation and module boundaries
src/config.rs         typed, validated startup configuration
src/telemetry.rs      stderr text/JSON logging
src/http/             router and the liveness endpoint
src/main.rs           configuration, logging, listener, graceful shutdown
tests/                integration, contract, concurrency and database suites
scripts/do-prechecks.py  authoritative pre-commit quality gate
scripts/ruff.toml     lint configuration for the Python tooling
design/               engineering record (baseline + S0-01 packet)
docs/                 this guide and the user-documentation plan
```

The library holds everything testable; the binary only wires startup. Domain,
persistence, authentication and adapter modules are introduced with their own
packets rather than as empty placeholders.

## 9. Remaining implementation and qualification gaps

Do not describe these as complete:

* Real-world qualification: a representative library corpus, NAS/NFS/container
  mount behaviour, named OpenSubsonic/Jellyfin clients, hardware passkeys, real
  Google/SMTP/Telegram delivery, and independent security review.
* Archive expansion remains out of scope. Single-file CUE segment extraction is
  now part of ingestion (ADR-0090); directory discovery, embedded tags, JSON
  metadata completion and CUE/NFO/M3U/SFV evidence are implemented.
* Automatic quality upgrades remain disabled until calibration is accepted, and
  external metadata-provider activation depends on authorized terms and
  credentials.
* Multi-instance session coordination; production PITR, secret rotation and
  off-host storage; hosted CI execution; publication of images, packages or
  releases.
* The public-share recipient UI and the retained Android/MeloAmp adaptation are
  separate applications outside this component.
* S6-04 historical apply and S6-05 production cutover remain on HOLD pending
  explicit owner authorization.

Open gates, packet evidence and remaining work are recorded in
[`design/IMPLEMENTATION-STATUS.md`](../design/IMPLEMENTATION-STATUS.md) and the
per-packet records under [`design/evidence/implementation/`](../design/evidence/implementation/).
