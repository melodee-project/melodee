# API 1.0.0 release baseline — implementation report

**Date:** 2026-11-30, America/Chicago  
**Scope:** `melodee-api` only; no sibling repository, production system or external
service was modified or accessed.  
**Status:** release baseline prepared and verified; **not published, not deployed
and not production-qualified.**

## 1. Starting state

| Item | Observed |
|---|---|
| Repository | `melodee-api` |
| Working tree | Clean |
| HEAD | `99148fd3fb5b76ea63e3c65ad60fe618e7037148` |
| OpenAPI contract | `1.8.0` |
| OpenAPI SHA-256 | `95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0` |
| Native URL major | `1` (`/api/v1`) |
| Paths / operations | 159 / 183 |
| Administrative operations | 76 |
| Schemas | 214 |
| Migrations | `0000`–`0057` (58 files, forward-only) |
| Design baseline | `0.2.0` (tag `design-v0.2.0`) |
| Previous implementation verdict | `COMPLETE — AUTHORIZED IMPLEMENTATION VERIFIED` |

The reference values supplied with the assignment were verified against the
repository rather than assumed.

### Public-release check

`git tag -l` and `git ls-remote --tags origin` listed only
`design-v0.2.0`/`refs/tags/design-v0.2.0`. There is no API release tag, GitHub
release, published container image or published package for the development-era
contract revisions. The `1.0.1`–`1.8.0` series was internal pre-release
engineering work, not a supported public API history. No conflict was found, and
no public compatibility history needed to be rewritten.

The design baseline identity remains `0.2.0`; the `design-v0.2.0` tag and the
design package's own version references are preserved. The root `VERSION` file is
now the release-version authority; the design baseline identity is recorded in
[`design/DOCUMENT-VALIDATION.md`](../../DOCUMENT-VALIDATION.md), the design package
and the tag.

## 2. Version declarations reconciled

| Declaration | Before | After |
|---|---|---|
| `VERSION` | `0.2.0` (design baseline) | `1.0.0` (release authority) |
| Cargo root package | `0.0.0` | `1.0.0` (inherits `[workspace.package]`) |
| `melodee-domain` | `0.0.0` | `1.0.0` (inherits `[workspace.package]`) |
| Internal crate dependency | `melodee-domain = "0.0.0"` | `melodee-domain = "1.0.0"` |
| `Cargo.lock` | `0.0.0` / `0.0.0` | `1.0.0` / `1.0.0` |
| Runtime `/healthz`, capabilities, metrics | `0.0.0` | `1.0.0` (from `CARGO_PKG_VERSION`) |
| CLI version output | none | `melodee-api --version` / `-V` → `melodee-api 1.0.0` |
| OpenAPI `info.version` | `1.8.0` | `1.0.0` |
| `X-Melodee-API-Version` | `1.8.0` | `1.0.0` |
| OpenAPI `ETag` | `"openapi-1.8.0"` | `"openapi-1.0.0"` |
| OpenAPI artifact SHA-256 | `95ef6337…` | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| `PROVENANCE.json` | schema `/1`, 1.8.0 | schema `/2`, 1.0.0, digest/counts/source revision |
| Container OCI labels | none | `version`, `revision`, `source`, `title`, `description`, `licenses` |
| CI/CD | existing gate workflow | added tag-triggered, non-publishing `release-verify` workflow |
| README / changelog / docs | 1.8.0 development references | 1.0.0 release baseline + preserved history |

No third-party dependency version was changed merely to align numbering. No
database migration, schema checksum, identity semantic or external protocol
version was changed.

### Design-baseline preservation

The design package still identifies itself as `0.2.0` throughout its architecture
documents and the `design-v0.2.0` tag remains. `VERSION` is a mutable release
declaration; the original design baseline identity is preserved separately rather
than rewritten. This distinction is documented in the ADR, README and development
guide.

## 3. OpenAPI 1.0.0 baseline

The artifact was regenerated with
`scripts/openapi-baseline.py` for release metadata only. The tool asserts that
`paths`, `components`, `security`, `servers` and every schema are unchanged before
writing.

| Item | Value |
|---|---|
| Artifact | `openapi/v1/openapi.json` |
| Version | `1.0.0` |
| SHA-256 | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| Bytes | 438,851 |
| Paths / operations | 159 / 183 |
| Administrative operations | 76 |
| Schemas | 214 |
| URL major | `1` |
| Source development revision | `99148fd3fb5b76ea63e3c65ad60fe618e7037148` |
| Previous development version | `1.8.0` |
| Previous development SHA-256 | `95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0` |
| Publication status | `not-published` |
| Production qualification | `not-qualified` |

`openapi/v1/PROVENANCE.json` (schema `/2`) records the source development
revision, candidate provenance, previous development version/digest/revision, new
digest and byte count, actual counts, the empty supported-public-version list and
the comparison paths. The previous artifact remains recoverable from Git at
`99148fd…`; no historical artifact was rewritten.

Metadata changes were limited to:

- `info.version`;
- `info.description` (release-baseline wording);
- `info.license` (corrected stale `Proprietary` placeholder to the repository's
  MIT license — non-functional metadata correction);
- `x-melodee-contract-status` (`published` → `release-baseline`, since the
  baseline is not published);
- `x-melodee-contract-provenance`.

## 4. Functional contract comparison

Evidence:

- [human-readable](openapi-diff-1.8.0-to-1.0.0.md)
- [machine-readable](openapi-diff-1.8.0-to-1.0.0.json)

Result: **no functional wire-contract changes.**

- Paths 159 → 159.
- Operations 183 → 183.
- Administrative operations 76 → 76.
- Schemas 214 → 214.
- Added/removed/changed operations: zero.
- Added/removed/changed schemas: zero.
- Security, servers and URL major unchanged.
- The normalized functional SHA-256 is identical before and after:
  `4d7c9b53656ca39f67faff1666cd2652632d31408b3152524be9c1ddaa9cab9d`.

A scripted normalization excluded only release metadata; the comparison is
reproducible with:

```bash
python3 scripts/openapi_diff.py \
  --old-ref 99148fd3fb5b76ea63e3c65ad60fe618e7037148 \
  --stem openapi-diff-1.8.0-to-1.0.0 --expect-identical
```

## 5. Versioning policy

[ADR 0010](../../../../design/adr/api/0010-ecosystem-versioning.md) records decision D38:

- `melodee-api` uses Semantic Versioning from `1.0.0`; PATCH corrections, MINOR
  compatible additions, MAJOR breaking contract changes; `/api/v1` preserved.
- `melodee-cli`, `melodee-auth-ui`, `melodee-admin-ui`, `melodee-android-app` and
  `meloamp` use `YYYY.M.PATCH`, unpadded month, PATCH starting at zero each month,
  determined from the actual release date and independent of each other and the
  API.
- Applications declare supported API contracts and required capabilities
  separately; Android `versionCode` stays independent and monotonic; published
  applications (especially MeloAmp) preserve upgrade identity and release history.
- Development-era revisions are historical, not public releases. A client pinned
  to 1.6.2/1.7.0/1.8.0 adopts 1.0.0 explicitly and does not add a permanent
  downgrade bypass.

## 6. Downstream handoff

[`docs/downstream-handoff.md`](../../../docs/downstream-handoff.md) now identifies
API 1.0.0 as authoritative, with the artifact path, source revision, digest,
counts, compatibility requirements, regeneration steps and per-application
instructions for the CLI, Auth UI, Admin UI, Android app and MeloAmp. It records
the numerical-lower-than-1.8.0 adoption rule and requires contract plus
disposable-live verification. No sibling repository was modified.

## 7. Release automation

- `scripts/release-version.py --check` validates `VERSION`, Cargo workspace and
  package inheritance, `Cargo.lock`, OpenAPI, provenance digest/counts, runtime
  derivation, Docker labels and primary documentation.
- `scripts/release-version.py --check --tag v1.0.0[-rc.N]` validates a release
  tag; an RC artifact version may be `1.0.0-rc.N` while the contract remains
  `1.0.0`.
- The `version` check is part of the pre-commit gate.
- `.github/workflows/release.yml` validates the tag, runs the full gate with a
  disposable PostgreSQL service, builds the release binary and container, checks
  runtime/CLI and OCI labels, and records metadata in the run summary. It does not
  publish, push, tag or create a GitHub release.
- OCI labels are derived from `VERSION`/`VCS_REF`; the image build refuses a
  `VERSION` build argument that differs from the checked-in file.
- No tag, GitHub release, package or image was created during this assignment.

## 8. Verification evidence

### Complete unfiltered gate

Command (disposable PostgreSQL cluster, no filtering, no reduced coverage):

```bash
bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py --no-color
```

Exit code: `0`.

```text
32 checks: 32 passed, 0 failed, 0 skipped, 0 warnings
RESULT: PASS — all checks executed and passed. Safe to commit; quote this verdict as evidence.
```

Elapsed approximately 62 seconds on the final warm run, including compile time.

All 32 checks executed, including `suite:database` (59 tests), `suite:ingest`
(16), `suite:api_v1` (66), `suite:security` (5), `suite:soak` (1), the new
`suite:cli_version` (1), and media/storage/auth/jobs/labeled-vector suites.
There were no skipped checks and no warnings.

### Targeted release checks

- `release-version.py --check`: VERSION, Cargo workspace/packages, Cargo.lock,
  OpenAPI, provenance digest/counts, runtime derivation, container labels and
  primary documentation agree.
- `openapi_diff.py --expect-identical`: zero functional changes; normalized
  functional SHA-256 identical.
- `cargo nextest run --test contract_api --test cli_version`: 9/9 passed,
  including served bytes, version header, ETag and both `--version`/`-V`.
- `cargo build --release --locked --bin melodee-api`: succeeded;
  `./target/release/melodee-api --version` printed `melodee-api 1.0.0`;
  binary SHA-256 `cac896b284e6b3cd6b59bda5a597932846dc89028b2802dfcb1d6c499a3177c0`.
- `docker build` with `VERSION=1.0.0` and `VCS_REF=99148fd…`: succeeded; image
  ID `sha256:0886ce124ea48b204a9191560a437bf6bb0344642f94675d173f2537dd76263e`.
  Labels reported `org.opencontainers.image.version=1.0.0` and
  `org.opencontainers.image.revision=99148fd3fb5b76ea63e3c65ad60fe618e7037148`.
- Container runtime: `/healthz` returned
  `{"status":"ok","service":"melodee-api","version":"1.0.0"}`; the served
  `/api/v1/openapi.json` was byte-identical to the artifact
  (SHA-256 `98abbf13…`), with `X-Melodee-API-Version: 1.0.0` and
  `ETag: "openapi-1.0.0"`.

### Manifest

`MANIFEST.sha256` was refreshed only for the intentional edits to `CHANGELOG.md`,
`README.md`, `VERSION`, `design/DECISIONS.md`, `design/adr/README.md` and
`docs/README.md`. No other design-package entry changed; the manifest check
verified all 40 entries.

## 9. Preserved history and scope limits

- No Git history was rewritten, squashed or removed.
- No migration was renumbered, modified or consolidated; `0000`–`0057` remain
  intact.
- No global blind replacement of historical version references: historical
  implementation reports, contract diffs, tests and ADRs retain the versions
  against which they were produced.
- No production access, real historical import, sibling-repository modification,
  commit, push, remote branch/tag creation, publication or deployment occurred.
- S6-04 (historical apply) and S6-05 (production cutover) remain **HOLD**.
- Independent security review and external qualification remain open.

## 10. Outcome

`COMPLETE — API 1.0.0 BASELINE ESTABLISHED AND VERIFIED; NOT YET PUBLISHED OR
PRODUCTION QUALIFIED.`

Literal final gate verdict: `RESULT: PASS — all checks executed and passed.
Safe to commit; quote this verdict as evidence.` (32/32 passed, 0 failed,
0 skipped, 0 warnings; elapsed approximately 62s including compile time). The report does not claim production approval,
publication or qualification.
