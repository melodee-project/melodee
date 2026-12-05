# 0006 — CalVer release versioning and contract declaration

**Status:** accepted local implementation of ecosystem ADR 0010.

## Context

The Melodee ecosystem separates API Semantic Versioning from application
Calendar Versioning. The Auth UI must not infer API compatibility from its own
release number, must not choose the numerically highest OpenAPI version, and must
not publish a future release date.

## Decision

1. Application releases use `YYYY.M.PATCH` with an unpadded month and a patch
   sequence starting at zero each month.
2. Until an actual release date is authorized, the version carries an `-rc.N`
   suffix: currently `2026.11.0-rc.0`. No release date is assigned.
3. The supported API contract and required capabilities are declared separately
   in `release-metadata.json` (`>=1.0.0 <2.0.0` plus the capability list).
4. `VERSION` is the human/release authority; `package.json`,
   `package-lock.json`, `release-metadata.json`, the build-time footer,
   `/version.json` and OCI labels must agree. `npm run version:check` enforces
   this.
5. Contract provenance is recorded separately in
   `contracts/openapi/PROVENANCE.json` and checked against the release metadata.
6. Release candidates are built locally with labels and emitted version metadata
   but are never tagged, pushed, published or deployed by automation in this
   repository.
7. A stable release changes `-rc.N` to the actual `YYYY.M.PATCH` only when the
   owner authorizes the actual release date.

## Consequences

* The app version does not claim API compatibility; the range and capabilities do.
* The first dashboard/UI release can move independently of the API and sibling
  applications.
* Version checks fail closed on drift between package, lockfile, metadata,
  runtime reporting and container labels.
