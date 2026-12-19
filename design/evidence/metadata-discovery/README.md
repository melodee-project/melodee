# Metadata discovery verification evidence

Date: 2026-12-19. Working branch: `sph.2026-12-19.01`, baseline HEAD
`213ead3bae483ba2b50ba37a4385806565221cee`. The supplied fixture corpus was
committed externally as `1173a5b` during the session; none of this
implementation is committed and all of it remains in the working tree.

## Implemented and exercised

- Shared crate `shared/melodee-metadata`, with its own lockfile, 33 passing tests
  across unit, fixture, registry, resolution, schema-example and supplied-corpus
  suites. `cargo fmt --check` and `cargo clippy --all-targets --locked -- -D
  warnings` pass.
- CLI local commands and nine process-level tests using the built executable,
  a clean home, no configuration/server and an unrelated working directory.
  These cover both command spellings, paths with spaces/Unicode, JSON reports,
  strict/partial, unsupported/malformed/IO outcomes, parser forcing and
  explanation, safe output, validation, directory inspection, conflict/readiness,
  deterministic generation/scan, and server-option rejection.
- API parser adapters use the shared decoder/parsers and the shared resolver now
  supplies final release and track title/position/disc decisions and conflicts.
  Ingestion stages the document to a private per-run file outside watched inputs,
  validates and reads it back, and constructs Release/Track input from that
  representation; the staging guard cleans file and directory. The API source
  suite has 37 passing tests including scoped v2 operator correction and staging
  round-trip cleanup; the full API library has 307 passing tests.
- Shared metadata commands are exercised inside the built CLI image and the API
  image builds with the named `melodee-metadata` context.
- CLI source archive contains sibling `cli/` and `shared/melodee-metadata/`
  directories. The archive was extracted and `cargo check --locked` passed there.
- Published schema examples validate with Ajv 8.20.0 against the checked-in JSON
  Schemas (generated v2, scoped operator v2 and diagnostic report).

## Commands and observed results

```text
cargo test --manifest-path shared/melodee-metadata/Cargo.toml --locked
  aggregate: 33 passed, 0 failed

cargo test --manifest-path api/Cargo.toml --lib --locked
  test result: ok. 307 passed; 0 failed; 0 ignored; 0 measured

python3 api/scripts/do-prechecks.py
  40 checks: 28 passed, 0 failed, 11 skipped, 1 warnings; 50.7s
  RESULT: PASS (with gaps)

python3 cli/scripts/do-prechecks.py
  18 checks: 18 passed, 0 failed, 0 skipped, 0 compiler warning(s); 21.21s
  RESULT: PASS

make -C cli package-release
  produced Linux x86_64 and source archives

make -C cli package-check
  checksum verification passed

docker build --build-context melodee-metadata=shared/melodee-metadata \
  -t melodee-cli:metadata-final3 cli
  image exported successfully
docker build --build-context melodee-metadata=shared/melodee-metadata \
  -t melodee-api:metadata-final3 api
  image exported successfully

make -C api test-ingest
  59 tests run: 59 passed, 1 skipped

bash api/scripts/dev-db.sh run --test auto_ingest
  7 tests run: 7 passed, 0 skipped

bash api/scripts/dev-db.sh run --test api_v1 inbound_operator_actions_retry_ignore_metadata_and_are_capability_gated
  1 test run: 1 passed, 129 skipped

make adr-check
  PASS: ADR governance (97 ADRs, 97 index entries, 118 legacy exception fields)

make versions
  PASS: product 1.15.0; API 1.15.0; admin-ui 2026.12.9; auth-ui 2026.12.2; CLI 2026.12.9

make contracts-check
  PASS: every consumer vendors the authoritative artifact byte-for-byte
```

The API gate's 11 skipped checks are the database-backed suites because
`MELODEE_TEST_DATABASE_URL` is not set in this host session. They are coverage
gaps, not passes. Its one warning is the pre-existing reviewed binary-fixture
hygiene inventory.

`make test` passed 264 distribution tests (5 skipped).

`python3 scripts/do-prechecks.py --components` passed its 40 distribution checks
(39 passed, 1 warning) and both API and CLI component gates; it failed on the
separately invoked admin-ui gate because the installed Node v24.23.0 does not
satisfy `>=22.23.1 <23`. This is an environment/toolchain prerequisite for an
unchanged component, not a metadata-discovery failure.

`make website-check` stopped before executing its checks:

```text
FAIL dependency and lockfile integrity: npm 12.2.3 does not satisfy engines.npm >=10 <12
```

The generated component content was refreshed with
`npm --prefix website run import:components`; the check-blocking npm version is
an environment mismatch, not a content-generation failure.

## Real command evidence

Successful EAC sample:

```text
SUCCESS             Applicable metadata was extracted reliably.
File                 eac-v1.6.log   582 bytes   UTF-8   20 lines
Parser               eac.log   application: Exact Audio Copy   version: 1.6
Selection            Exact Audio Copy product header
Field                  Value                            Source
release.artist         Unknown Artist                   eac-v1.6.log line 3
release.title          Unknown Title                    eac-v1.6.log line 3
line 2 RIP_DATE_IGNORED             extraction or verification date cannot establish a release year
```

Partial CUE sample:

```text
PARTIAL             Usable data was recovered with 0 error(s) and 1 warning(s); review the affected items.
file CUE_INDEX_MISSING            Track 2 has no usable INDEX 01
```

Unsupported prose sample:

```text
UNSUPPORTED_FORMAT  No registered parser recognized this content.
NO_SUITABLE_PARSER           no parser matched positive content evidence
```

The machine report is validated against the diagnostic report schema, while
`--show-metadata` emits a separate v2 document that validates against the
metadata schema. An inspect run over the conflicting-year scenario retained:

```text
Conflicts
year release: unresolved
Readiness
Unresolved conflicts: 1
```

## Remaining gaps and qualification

- Automatic ingestion now stages, validates/reads back and consumes the
  canonical v2 document for release and Track decisions. Technical CUE
  boundaries/source identity and multi-valued performance-billing/compilation
  classification remain adapter-owned. The final API metadata gate still reports
  its database-backed suites as skipped because that gate run had no
  `MELODEE_TEST_DATABASE_URL`; the same suites were run separately with the
  disposable harness and passed as listed above.
- Database-backed API/auto-ingest suites were not run in this host session.
- The supplied EAC/XLD public samples were recognized, and the reviewed fixture
  subset covers representative cases. Private collections and unrepresented
  versions remain unqualified. EZ-CD has no reviewed public sample in this
  collection; its existing family recognition is not extended by speculation.
- The website verification command is blocked by the installed npm version, as
  recorded above.
