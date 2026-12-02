# S0-01 — Repository bootstrap (implementation record)

**Packet:** S0-01 Bootstrap, [START-HERE](START-HERE.md) §3.
**Baseline:** design 0.2.0 (`VERSION`), read before editing: `AGENTS.md`,
`README.md`, `design/DECISIONS.md`, `design/PRD.md`, `design/SPEC.md`,
`design/IMPLEMENTATION.md`, `design/VALIDATION.md`, `design/START-HERE.md`, plus
ADRs 0002/0006 and architecture 05/07 for the storage, operations and API
boundaries touched here.
**Status:** implemented and verified on one reference machine; **S0 is not
complete and the project is not done.** Gate V20 is partially closed for the
bootstrap scope only; every other S0 gate remains open.

This record is engineering documentation. User-facing commands live in
[docs/development.md](../docs/development.md).

## 1. Scope, requirements and decisions

Implemented in this packet:

| Area | Content |
|---|---|
| Headless service boundary | `melodee-api` builds as a library plus a thin binary; no UI assets, no web dependencies, no legacy code carried over |
| Reproducible build | Pinned Rust 1.100.1 with `rustfmt`/`clippy`, edition 2024, committed `Cargo.lock`, exact direct dependency versions |
| Typed configuration | Validated environment configuration with fail-fast errors and one precedence rule |
| Logging | stderr text or JSON via `tracing`; no log rows in any database (there is no database) |
| HTTP surface | One route: process liveness (`GET /healthz`). Readiness deliberately absent |
| Test separation | Fast unit suite; separate integration, contract, bounded-concurrency and (failing-by-design) media entry points |
| Static policy | `rustfmt`, `clippy -D warnings`, `cargo-deny` licenses/bans/sources/advisories, committed `deny.toml` |
| CI | SHA-pinned workflow running the above (authored, **not yet executed**) |
| Safe configuration example | `.env.example` with no secrets and a stated no-dotenv rule |

Requirement and acceptance references: **APP-01** (headless, independently
buildable API), **OPS-05/OPS-06** (logs outside PostgreSQL; typed configuration,
sanitized diagnostics — partially, see open gates), **ENG-02** (fast deterministic
unit tests, separate suites), **ENG-05** (dependency/license review), **D10–D15**
(separation and the binary-free database rule), **D29** (test feedback loop).
Acceptance cases A30 (binary-free persistence) and A45 (health/log/config
inspection) cannot pass yet: there is no schema, no credential and no metrics
surface. They are **not** claimed.

Deliberately **not** implemented (per packet scope): Catalog identity, credits,
memberships, MQS, PostgreSQL schema/migrations, SQLx, authentication, ingestion,
media probing/normalization, jobs, notifications, metrics, OpenAPI generation,
OpenSubsonic/Jellyfin adapters, admin/auth UI, CLI, containers, deployment.

## 2. Repository structure decision

```text
Cargo.toml              package melodee-api 0.0.0 (lib `melodee_api` + bin `melodee-api`)
rust-toolchain.toml     channel 1.100.1, components clippy + rustfmt, profile minimal
Cargo.lock              committed; version 4; 71 packages
deny.toml               dependency, license, ban and source policy
Makefile                toolchain, build, check, test, suite and policy entry points
.env.example            documented variables, no secrets
src/lib.rs              crate boundary documentation
src/config.rs           typed settings, validated on construction
src/telemetry.rs        text/JSON stderr subscriber
src/http/mod.rs         router, state, build identity
src/http/health.rs      liveness contract type and handler
src/main.rs             startup, listener, graceful shutdown
tests/integration_http.rs   7 in-process HTTP tests
tests/contract_api.rs       3 serialized-contract tests
tests/scale_smoke.rs        1 bounded concurrency smoke test
scripts/do-prechecks.py     authoritative pre-commit quality gate (all checks, one verdict)
.github/workflows/ci.yml    SHA-pinned CI definition
docs/development.md         verified developer commands
design/                     this record + license evidence
```

**Single crate, no speculative modules.** A workspace with `domain`, `db`,
`auth` and `storage` crates would have had no content and would have implied
boundaries that S0-02 has not designed yet. The enforced boundary in this packet
is library-versus-binary: everything testable lives in the library, the binary
only parses configuration, installs logging, binds and serves. When S0-02
produces real identity/relational contracts, the domain code becomes its own
crate so that "domain crates do not depend on the application crate" is a
compile-time fact rather than a convention. SQLx, Utoipa, Clap and cache crates
are likewise deferred: none has a caller yet, and pinning them now would lock
API/licence decisions that V05/V09/V10 have not made.

**Why a route exists at all.** A headless service with no endpoint could not
demonstrate that the transport, state, serialization and test boundaries work.
Liveness is the smallest endpoint whose behavior is defined by the design
(architecture 05 §10) and which asserts nothing about unimplemented features.

## 3. Toolchain selection and compatibility

| Item | Selected | Evidence |
|---|---|---|
| Compiler | Rust 1.100.1 (`20ddd0171`, 2026-11-25) | `rustup show active-toolchain` reports `1.100.1-x86_64-unknown-linux-gnu (overridden by rust-toolchain.toml)`; `cargo 1.100.1` |
| Components | `clippy`, `rustfmt`, `profile = minimal` | Installed for the pinned toolchain; `make check` runs both |
| Edition / MSRV | edition 2024, `rust-version = "1.100"` | Declared MSRV equals the pinned release because no job builds an older compiler; an untested wider MSRV would be a false claim |
| Dependency MSRVs | axum 1.80, tokio 1.85, serde 1.56, serde_json 1.71, tracing 1.65, tracing-subscriber 1.65, tower 1.64, tower-http 1.64 | `rust-version` fields from the crates.io index; all satisfied by 1.100.1 |
| Platform | Fedora 45, x86_64, kernel 7.3.6-300.fc45, AMD Ryzen 9 3900X (12C/24T), 62 GiB RAM | Reference machine for §5 timings |

1.100.1 was chosen over the older installed channels because it is the current
stable release of the pinned line, it is what `cargo`/`rustc` default to on this
machine, and it satisfies every selected dependency's MSRV. Rolling the pin
forward is a reviewed change: update `rust-toolchain.toml`, `Cargo.toml`
`rust-version` if needed, and rerun `make check test-local` plus `make deny`.

**Not verified:** other architectures (arm64), other operating systems, musl
static builds, cross-compilation, container base images, and an MSRV job. V20 is
therefore only partially closed.

## 4. Dependency and license review

Direct dependencies (resolved versions from `Cargo.lock`, licences read from the
resolved packages, not from project marketing):

| Crate | Resolved | Licence | Why this crate, and why not an alternative |
|---|---|---|---|
| `axum` | 0.8.9 | MIT | Candidate HTTP stack in SPEC. Router-centric, no macro-heavy framework, `Router` is clonable for in-process tests. Alternative: actix-web (second runtime/ecosystem) — rejected |
| `tokio` | 1.54.1 | MIT | Candidate runtime; needed for `net`, `signal`, `rt-multi-thread`, `macros` |
| `serde` (+`derive`) | 1.0.229 | MIT OR Apache-2.0 | Candidate serialization; the API contract types derive on it |
| `tower-http` | 0.6.11 | MIT | `TraceLayer` request logging. Version held in axum 0.8.9's own `^0.6.8` range to avoid two tower-http versions |
| `tracing` | 0.1.44 | MIT | Structured events with stable fields (OPS-05) |
| `tracing-subscriber` | 0.3.23 | MIT | `env-filter` for validated filter directives, `fmt` for text, `json` for collected logs |
| `tower` (dev) | 0.5.3 | MIT | `ServiceExt::oneshot` so suites need no listening socket |
| `serde_json` (dev) | 1.0.154 | MIT OR Apache-2.0 | Contract assertions on the serialized body |

Rejected or deferred, with the reason recorded so the next packet does not
re-litigate it silently:

* **SQLx / any database driver** — no schema exists (S0-02). Adding it now would
  create an unconfigured pool and an untested readiness claim.
* **Utoipa or another OpenAPI generator** — the contract suite pins the one
  implemented response shape; generator choice belongs to the APP-06/V09 work.
* **Clap / Reqwest** — those are `melodee-cli` concerns, a separate repository.
* **Dotenv loaders** — an extra implicit configuration source conflicts with the
  single-precedence rule; the environment is documented instead.
* **`anyhow` / `thiserror`** — one small error enum exists, so a derive crate
  (and its proc-macro dependency) would earn nothing yet.
* **`chrono`/`time`, UUID, Moka, FFmpeg bindings** — no caller in this packet.

### Transitive licence inventory

Full resolved list with versions: [`evidence/s0-01-dependency-licenses.txt`](evidence/s0-01-dependency-licenses.txt)
(71 packages). Categories found: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception,
BSD-3-Clause, BSL-1.0, Unicode-3.0, Unlicense.

Individual review notes:

| Licence | Packages here | Assessment |
|---|---|---|
| MIT / Apache-2.0 / Apache-2.0 WITH LLVM-exception / BSD-3-Clause / Unicode-3.0 | the large majority | Permissive; compatible with an MIT-licensed project; notice obligations satisfied by keeping licence texts in the dependency sources |
| BSL-1.0 | `ryu` 1.0.23 | Boost Software Licence: permissive, no copyleft, no advertising clause. Accepted |
| Unlicense | `memchr` 2.8.3 | Public-domain dedication; also offered under MIT by upstream. Accepted |
| LGPL/GPL/AGPL/MPL/SSPL | none | Not present. Explicitly outside the allowlist in `deny.toml` |

Policy enforcement: `deny.toml` allows only the licences above with
`confidence-threshold = 0.93`, denies wildcard requirements and unknown
registries/git sources, and treats yanked crates as a hard failure. No crate is
exempted from the allowlist. `cargo deny check` reports
`advisories ok, bans ok, licenses ok, sources ok`.

One accepted warning rather than an error: `bans` reports two versions of `syn`
(2.0.119 via `tokio-macros`/`tracing-attributes`, 3.0.10 via `serde_derive`).
Both are build-time proc-macro dependencies from crates.io; nothing links two
`syn` copies into the service binary. `multiple-versions` is therefore `warn`,
not `deny`, and a duplicate of a *runtime* dependency must still be justified in
review.

### Project licence

The repository declares **MIT** (`LICENSE`, held from the 0.2.0 baseline package,
"Copyright (c) 2026 Melodee"). The design baseline says the project licence is an
explicit decision rather than something the PRD establishes, so this record
documents that the bootstrap inherited MIT rather than deciding it. `Cargo.toml`
declares `license = "MIT"` and `publish = false`.

**Unresolved licence decisions (open, blocking later packets):**

1. **Media tooling distribution.** D17 requires MP3 320 kbps CBR/48 kHz
   normalization, which implies FFmpeg with libmp3lame (LGPL/GPL depending on the
   build) and possibly Chromaprint (LGPL). Invoking them as separate executables
   keeps them outside this crate's MIT source, but shipping or tuning a build and
   the container image is a distribution decision that needs its own record at
   V12/V20. Not decided here.
2. **Optional provider/artwork and metadata snapshot datasets** (decentdb,
   MusicBrainz-derived data, artwork) — data licences and attribution terms are
   V10 evidence, not covered by source-code licences.
3. **Future security crates** for OIDC/WebAuthn (V06) — a maintained library may
   carry MPL-2.0 or similar; that would require an explicit recorded decision
   before it is added to the allowlist.

## 5. Verification evidence

Reference machine and conditions: see §3. `target/` state is stated per
measurement. Cargo registry and git caches were already populated on this
machine, so "cold" here means *no build artifacts*, not *no downloaded crates*;
network fetch time is excluded and was not measured.

| # | Command | Result |
|---|---|---|
| 1 | `make toolchain` | `rustc 1.100.1`, `cargo 1.100.1`, toolchain overridden by `rust-toolchain.toml` |
| 2 | `cargo clean && /usr/bin/time cargo build --all-targets` | **cold debug build 8.38 s wall**, max RSS 448 MB (cargo reports 8.34 s) |
| 3 | `/usr/bin/time cargo build --release --bin melodee-api` (fresh release profile) | **cold release build 11.16 s wall**, max RSS 471 MB; binary 3,466,952 bytes |
| 4 | `make test` ×3 (warm) | **0.20 s / 0.18 s / 0.18 s wall**; 10 tests passed each run; nextest reports 0.007 s of test time |
| 5 | `make test-doctests` (warm) | 1 doctest passed; 0.34 s wall |
| 6 | `make test-integration` (warm) | 7 tests passed; 0.18 s wall |
| 7 | `make test-contract` (warm) | 3 tests passed; 0.17 s wall |
| 8 | `make test-scale` (warm) | 1 test passed; 2,000 requests at concurrency 8 in 11.2 ms (≈178,600 req/s in-process); 0.18 s wall |
| 9 | `make test-local` (warm) | unit + integration + contract, 20 tests passed in three nextest runs; 0.55 s wall |
| 10 | `make test-media` | exits non-zero (3) with an explicit "no media suite exists yet" message — no false pass |
| 11 | `make check` (warm) | 0.29 s wall; `rustfmt --check`, `clippy -D warnings`, `cargo check` all clean |
| 12 | `cargo deny --all-features check` | `advisories ok, bans ok, licenses ok, sources ok` |
| 13 | Run binary with `MELODEE_LOG_FORMAT=json` | JSON log lines; `curl /healthz` → `{"status":"ok","service":"melodee-api","version":"0.0.0"}`; unknown path → `404` |
| 14 | `kill -TERM` on the running binary | exit code 0; logs `termination signal received; shutting down` then `shutdown complete` |
| 15 | `MELODEE_HTTP_BIND=` (blank) | startup fails with an actionable configuration error, exit code 1 |
| 16 | `python3 scripts/do-prechecks.py` (full gate, warm) | **21 checks: 17 passed, 0 failed, 4 skipped; 2.4–2.6 s including compile time**; skips are the planned media/database/security/soak suites. Verdict `PASS (with gaps)` |
| 17 | `python3 scripts/do-prechecks.py -v --only deny --only advisories` | child output streamed live through the verbose channel |
| 18 | Interactive run under a pty (`pty.spawn`) | the running check is rewritten in place with elapsed seconds, then replaced by its result row; no duplicated or garbled lines |
| 19 | `python3 scripts/do-prechecks.py --fast` | 7 checks, 0.9 s; prints an explicit non-gate verdict |
| 18 | Forced failures: broken relative doc link, deleted required suite, unformatted file | each exits 1, prints the failing command and output tail, and refuses the verdict; test edits reverted |
| 19 | `python3 scripts/do-prechecks.py --only nope` | exits 2 with `unknown check name(s)`; a typo cannot yield a passing gate |
| 20 | `sha256sum -c MANIFEST.sha256` | all entries verify. The manifest's baseline entries for `README.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/README.md` and `design/VALIDATION.md` were refreshed because this packet edited those documents (implementation status, changelog entry, V20 pointer); no other baseline entry changed and the manifest still covers only the 0.2.0 design package, not new implementation files |

Interpretation limits:

* Nothing in rows 2–13 proves Catalog, persistence, storage, authentication,
  ingestion or scale behavior; those features do not exist.
* Row 4 measures a 10-test suite. It is evidence that the *harness* is fast, not
  that later domain suites will be. The design's proposal of roughly 30 s for a
  warm unit run (VALIDATION, performance contract) is not yet tested at volume.
* The bounded concurrency smoke is not ENG-03 scale qualification.
* `cargo-deny` 0.20.2, `cargo-nextest` 0.9.136, `rustfmt`/`clippy` versions are
  recorded but only the compiler is pinned; the helper tools are installed
  locally and unpinned in `Makefile`. See open items.

## 6. Configuration, health and secret decisions

* **One precedence rule.** Environment, then default. No `.env` parsing, no file
  layer, no runtime layer. This satisfies the "do not allow two competing
  writable sources" rule of architecture 05 §9 for the values that exist now;
  the versioned file/runtime layers arrive with the settings schema.
* **Fail fast.** Unknown values are rejected with a message naming the variable
  and the accepted form; blank values are errors instead of silent defaults. A
  wrong `MELODEE_HTTP_BIND` must not turn into "listen somewhere unexpected".
* **Loopback default.** `127.0.0.1:8080`. Exposing the API is a deployment
  decision that requires the authentication work of S3, not a default.
* **No secrets.** No setting carries a credential, so nothing needs redaction
  yet. The rule is recorded in `src/config.rs` and in the S0-01 record: the first
  secret-bearing setting must be a type whose `Debug`/`Display` never print the
  value, and startup logging must not echo it.
* **Liveness only.** `/healthz` answers whether the process can serve. Readiness
  is absent because readiness must reflect the database and initialization
  state; publishing a ready-by-default endpoint would be an operational lie. The
  contract test pins the current field set so adding readiness or a versioned
  error envelope is a visible change.
* **Logs leave the database alone.** Text or JSON on stderr; JSON is one object
  per line for collectors. ANSI escapes are emitted only when stderr is a
  terminal.
* **Version semantics.** `Cargo.toml` version is `0.0.0`: the design baseline
  version is not a server version, and no API/contract version is established in
  this packet.

## 7. Open gates

| Gate | Status after S0-01 | What is still missing |
|---|---|---|
| V20 Dependency, toolchain, deployment, test budgets | **Partially closed (bootstrap scope)** | Multi-arch/multi-OS and container-image validation; MSRV job; published build/run documentation for containers; helper-tool pinning (`nextest`, `cargo-deny`); representative suite budgets at real volume; media-tool licence decision (§4) |
| V01 Track equivalence corpus | Open | Labelled corpus and policy thresholds |
| V02 Identifiers/redirects | Open | S0-02 deliverable |
| V03 Identity creation under concurrency | Open | S1 |
| V04 Digests/fingerprints, binary-free persistence | Open | Algorithm/format choice; no persistence exists to review yet |
| V05 Normalized schema, indexes, search sufficiency | Open | S0-02 migrations and query plans |
| V06 Native authentication foundation | Open | S0-06 spike |
| V07 Compatibility authentication/external IDs | Open | S0-06/0-07 spike plus real clients |
| V11 Filesystem publication/mount anchoring | Open | S0-05 spike |
| V16 Scheduler ownership/resource accounting | Open | S0-07 spike |
| V22 Required facts/flag registry | Open | S0-03 |
| V23 Deterministic MQS/preferred-asset policy | Open | S0-03 |
| V25 Metric dictionary/capture contracts | Open | S0-04 |

Explicitly **not** claimed: S0 complete, project complete, production-ready,
A30/A45 passing, scale qualified.

## 8. What S0-02 needs from this packet

S0-02 (identity and relational contracts) can start now and should not have to
re-open bootstrap decisions. It needs:

1. **A build and test harness that already works** — available: the pre-commit gate
   (`python3 scripts/do-prechecks.py`, `make prechecks`) is green, and it subsumes
   `make check`, `make test`, the suite targets and `make deny`. S0-02 must keep it green and
   add its new suites to the expectation table in the script rather than bypassing it.
2. **A place for domain code with the right dependency direction.** Add
   `crates/melodee-domain` (no HTTP/DB/async runtime dependencies) and keep
   `src/http` an adapter. The domain crate must not depend on the application
   crate; consider a CI check that the domain dependency tree contains no
   `axum`, `tokio` or `sqlx`.
3. **A binary-free persistence review path.** The first migration set must be
   reviewed for binary columns, large objects and object payloads encoded as
   text/JSON (A30). Nothing in this packet stores data, so the check is a review
   obligation, not an automated one; an automated check should be added with the
   first migration.
4. **Toolchain and licence policy already fixed.** New dependencies (SQLx,
   UUID, time, etc.) must be added with resolved versions, licences and a
   recorded justification, then `make deny` must stay green. Do not exempt a
   crate from the licence allowlist to avoid a decision.
5. **Test suite labels.** Put migration/schema tests in a suite that needs a
   database service (a new `make test-database` target, not `make test`), so the
   fast unit loop stays dependency-free.
6. **A server-version decision.** `0.0.0` is a placeholder; the first API
   contract should carry an explicit contract/schema version independent of the
   design baseline version.

## 9. Blockers and risks carried forward

| Item | Impact | Disposition |
|---|---|---|
| CI workflow has never run on a hosted runner | CI is not evidence yet; a runner may reveal a missing tool, a licence check network failure, or an action pin problem | Needs one real run (push/PR) before it can be cited; this packet did not publish or push anything |
| Only x86_64 Linux verified | "Builds everywhere" is unproven | Add an arm64 job or a documented supported-platform statement with V20 |
| Registry cache was warm for the cold measurements | Cold numbers exclude dependency download | Pull/cache behaviour must be stated when quoting build times; a true no-cache build remains unmeasured |
| Helper tools unpinned (`nextest` 0.9.136, `cargo-deny` 0.20.2) | Suite/policy results could differ across machines | Pin via CI action inputs and document minimum versions; consider `cargo-binstall`/toolchain file pinning |
| Advisories check needs the RustSec database over the network | Offline or isolated CI fails this target | Accepted for now; document the offline fallback (`make deny-licenses deny-bans deny-sources`) |
| Media-tool licensing undecided (§4) | Blocks packaging decisions and V12 | Record the decision with the media work packet; do not add FFmpeg to the build before it |
| `MELODEE_*` unknown keys ignored | A typo'd variable silently does nothing | Reject/warn once the versioned configuration schema exists |

No production data, credential, historical export or binary object was added to
the repository. Nothing was published, deployed, pushed, or changed in the
existing Melodee repositories (`melodee-api` origin was not pushed to). The
legacy C# system and database were not accessed.
