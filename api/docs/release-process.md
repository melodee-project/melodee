# Release process and versioning operations

This document describes how the Melodee ecosystem prepares and versions releases.
It is a **prepared process**, not a publication authorization. The first
published baseline is `1.7.0` (tag `v1.7.0`); `1.8.0` through `1.11.0` are the
published MINOR releases over it, `1.11.1` is the published PATCH release over
the `1.11.0` contract, `1.12.0` is the published MINOR release over the
`1.11.1` contract, `1.13.0` is the published MINOR release over `1.12.0`,
`1.14.0` is the published MINOR release over `1.13.0`, `1.15.0` is the published
MINOR release over `1.14.0`, `1.16.0` is the published MINOR release over
`1.15.0`, `1.17.0` is the published MINOR release over `1.16.0`, and `1.18.0` is
the current release over the published `1.17.0` contract. Production qualification remains a separate
owner-authorized gate.
Tag creation, GitHub releases, registry pushes, container publication and
production deployment require separate explicit owner authorization.

The normative policy is [ADR-0016](../../design/ADR/0016-ecosystem-versioning.md).

## Version authorities

| Surface | Authority | Enforcement |
|---|---|---|
| API release | Root `VERSION` | `scripts/release-version.py --check` (`version` precheck) |
| Cargo packages | `[workspace.package] version` inherited by both crates | `version` precheck + `Cargo.lock` |
| Runtime/CLI | `env!("CARGO_PKG_VERSION")` | `version` precheck + contract/CLI tests |
| OpenAPI | `openapi/v1/openapi.json` `info.version` | `version` precheck + `openapi` check + contract tests |
| Artifact digest | `openapi/v1/PROVENANCE.json` | `version` precheck |
| Container | `org.opencontainers.image.version` from `ARG VERSION` | `version` precheck + release workflow |
| Applications | Each repository's release date (`YYYY.M.PATCH`) | Owned by each application repository |

No first-party Cargo package may declare a version independent of the workspace.
The Dockerfile default and the primary documentation are derived declarations and
are checked for drift.

## API release increments

- **PATCH** — backward-compatible correction.
- **MINOR** — backward-compatible addition.
- **MAJOR** — breaking API contract change; requires a new URL major.
- `/api/v1` remains the URL major for the 1.x line.

## Stable API release checklist

All steps run against the final candidate in the working copy. Commits and tags
are created by the repository server/owner, not by an agent session.

1. **Choose the API version** from the change: patch, minor or major. For an
   application, determine `YYYY.M` from the actual release month; do not assign a
   future date. `PATCH` starts at `0` each month.
2. **Set `VERSION` and the Cargo workspace version** to the same stable value.
   Both crates inherit `version.workspace = true`; update `Cargo.lock` through the
   locked toolchain.
3. **Regenerate the contract's release metadata.** For an ordinary MINOR or
   PATCH release over the previous published contract:
   `python3 scripts/openapi-baseline.py --release-kind increment --version <version> --adr <ADR-NNNN> [--adr ...] --apply`.
   The tool derives the increment from the two version numbers, records the
   previous contract as published and supported, and refuses a MAJOR (which
   needs a new URL major), a version that does not increase, a missing or
   unknown `--adr`, and any `--previous-status` that calls a published contract
   unpublished. Use `--release-kind baseline` only for a deliberate
   first-official-baseline reset from a development-era artifact. Then generate
   the comparison:
   `python3 scripts/openapi_diff.py --old-ref <previous-rev> --stem openapi-diff-<old>-to-<new> --expect-identical`
   for a metadata-only reset, or omit `--expect-identical` for an ordinary
   additive contract change and review every functional entry.
   `openapi-baseline-test.py` (the gate's `release-metadata` check) covers both
   kinds and every refusal.
4. **Update the changelog and user documentation** for the release. Keep
   historical development-era entries intact; do not rewrite the versions against
   which past work was performed.
5. **Check version consistency:**
   `python3 scripts/release-version.py --check`.
6. **Run the complete unfiltered gate** against the final candidate:
   `make prechecks` (or `bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py`).
   A full `RESULT: PASS` with no gaps in required suites is required.
   Then run `make release-check` for the CI-only surfaces the local gate does
   not cover: the hosted fuzz job (pinned nightly toolchain, cargo-fuzz build
   and short runs over every target) and website component content freshness.
   Both must pass before the release PR is opened.
7. **Build and inspect release artifacts** (requires authorization before
   publication):
   - `cargo build --release --locked --bin melodee-api`
   - `./target/release/melodee-api --version` → `melodee-api <version>`
   - `docker build --build-arg VERSION="$(cat VERSION)" --build-arg VCS_REF="$(git rev-parse HEAD)" -t melodee-api:"$(cat VERSION)" .`
   - `docker image inspect` → `org.opencontainers.image.version` and
     `org.opencontainers.image.revision` match.
8. **Verify the served contract and provenance** from a disposable instance:
   - `GET /api/v1/openapi.json` bytes equal `openapi/v1/openapi.json`;
   - `X-Melodee-API-Version` equals `VERSION`;
   - `ETag` equals `"openapi-<version>"`;
   - SHA-256 equals `PROVENANCE.json`;
   - `openapi/v1/PROVENANCE.json` records the matching `contractVersion`,
     `artifactSha256`, `artifactBytes`, path/operation/administrative/schema
     counts and the explicit `not-published` / `not-qualified` state;
   - `make contracts-generate` and `make contracts-check` pass, and every
     vendored copy, generated consumer and pin matches the new digest.
9. **Verify migrations** against a disposable database:
   - the latest forward-only migration is `0120` (`playback_presence_occurrence`);
   - an applied migration was not edited; a schema change adds a new file;
   - `melodee-api migrate --check --require-current` reports no pending or
     downgrade migrations;
   - `docs/migration-runbook.md` and the backup/restore rehearsal cover the new
     migration.
10. **Create the release tag only after authorization** — `v<version>` for stable.
   The release workflow (`.github/workflows/release-verify.yml`) re-runs the tag check and
   the gate, asserts the checked-out commit is exactly the tag commit, builds the
   binary and image, and records non-published artifact metadata. It does not push
   images or create a GitHub release by default.

## Manual release verification

The `release-verify` workflow can also be started manually (`workflow_dispatch`)
with a required `tag` input. The checkout selects that revision explicitly: a tag
push checks out `github.ref`, while a manual run checks out `inputs.tag`. It never
validates a tag while building the default branch.

Immediately after checkout, before any tooling or gate step, the workflow
resolves `refs/tags/<tag>^{commit}` and compares it with `git rev-parse HEAD`, and
asserts that `git describe --tags --exact-match HEAD` names the requested tag
(when several tags point at the same commit, the requested tag must be among
`git tag --points-at HEAD`). A mismatch fails the run and prints both commit ids
and the observed tag; nothing is built. Annotated tags are dereferenced to their
commit, and lightweight tags are supported.

The verified commit is printed in the log and run summary together with its
exact Git tree SHA, recorded as the release metadata `tagCommit`, and passed as
the container `org.opencontainers.image.revision` (`VCS_REF`) label. Product PRs
are verified by the aggregate PR gate and fail-closed verified-tree verifier
(ADR-0092); the tag run remains the final exact-tag/source verification. A
manual dispatch is verification only: it does not create a tag, publish an
image, or create a GitHub release.

## Release candidates

A release candidate may be built without changing the stable source baseline:

- Tag: `v1.0.0-rc.N`.
- Container/artifact version: `1.0.0-rc.N`.
- `VERSION`, Cargo metadata and OpenAPI `info.version`: remain `1.0.0`.
- The RC is not a supported release and must not be documented as published.
- `python3 scripts/release-version.py --check --tag v1.0.0-rc.1` validates the
  tag and prints the artifact/contract split.

The published baseline is `v1.7.0` and the current release is `1.18.0`; RC tags
remain disposable verification artifacts.

## Reproducibility and packaging metadata

- Builds use `--locked` and the pinned `rust-toolchain.toml`.
- `Cargo.lock` is part of the candidate and is checked for version agreement.
- The container build passes `VERSION` and the verified tag commit as
  `VCS_REF` OCI labels, and the workflow checks the built image's
  `org.opencontainers.image.revision` label against that commit; the build
  stage refuses a `VERSION` build argument that differs from the checked-in
  `VERSION` file.
- A release build should be repeated and its SHA-256 recorded; bit-for-bit
  reproducibility across hosts is a qualification task, not yet proven.
- The media-tool licence decision in [licences](licenses.md) remains a publication
  blocker for a distributed image.

## Publication and qualification gates

The following remain **outstanding** and are not satisfied by this release
preparation:

- independent security review (`SEC-01`, `SEC-02`);
- real library, NAS, provider, Google/SMTP/Telegram, hardware passkey and named
  compatibility-client qualification;
- production-like restore and upgrade rehearsal (`RESTORE-01`, `UPGR-01`);
- media-tool distribution/licence decision (`LIC-01`);
- registry access, image signing/scanning and multi-arch publication
  (`DEPLOY-01`);
- S6-04 historical apply and S6-05 production cutover, both on **HOLD**.

See [the external qualification ledger](../design/evidence/implementation/external-qualification-ledger.md).

## Application releases

`melodee-cli`, `melodee-auth-ui`, `melodee-admin-ui`, `melodee-android-app` and
`meloamp` use `YYYY.M.PATCH` determined from their own release date. They declare
their supported API contract range and required capabilities separately, and
Android keeps an independent monotonically increasing `versionCode`. Existing
package identity, signing keys and update channels are preserved. The API
repository does not modify sibling repositories.
