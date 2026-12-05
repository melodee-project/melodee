# ADR 0010 — Ecosystem release versioning

**Status:** Accepted  
**Date:** 2026-11-30  
**Decision register:** D38  
**Supersedes:** the unversioned pre-contract server scaffolding (`0.0.0`) and the
implicit development-era OpenAPI revision series (`1.0.1` through `1.8.0`)

## Context

`melodee-api` implemented the Canonical Music Architecture backend while its HTTP
contract was revised repeatedly as development proceeded. Those revisions were
internal engineering revisions (`1.6.2`, `1.7.0`, `1.8.0`, and earlier). None was
published as a supported public API version: the repository has no API release
tags, no published container image and no GitHub release for them. The sole tag
is `design-v0.2.0`, which identifies the design package, not an application or API
release.

Before downstream applications integrate, the ecosystem needs one release
baseline and one versioning rule that both the API and its clients can implement
without inventing a compatibility exception. The completed `1.8.0` contract
revision is numerically higher than `1.0.0`, so a naive "latest semantic version"
rule would wrongly keep clients on an unreleased development revision.

## Decision

### `melodee-api`

1. **Semantic Versioning.** The API service and its native contract are released
   together under `MAJOR.MINOR.PATCH`. `VERSION`, the Cargo workspace version,
   the package version and OpenAPI `info.version` are the same value.
2. **First official baseline is `1.0.0`.** It is the first release baseline for
   the API and the server application.
3. **After the first official release:**
   * `PATCH` — backward-compatible corrections (documentation, metadata,
     implementation fixes that do not change observable contract behavior).
   * `MINOR` — backward-compatible additions (new optional fields, operations or
     request parameters that do not break existing clients).
   * `MAJOR` — breaking API contract changes (removed operations, incompatible
     schema changes, incompatible authentication or authorization semantics).
4. **The `/api/v1` URL namespace is preserved.** An incompatible change requires
   a new URL major; existing published operations are never removed or redefined
   in place. Whether an older major remains served after a newer major exists is
   a separate support decision made at that time, not a retroactive rewrite.
5. **Development-era revisions are history, not public versions.** `1.0.1`,
   `1.1.0`, `1.6.x`, `1.7.x` and `1.8.0` remain preserved in Git, the changelog,
   contract comparisons and implementation evidence. They are never represented
   as supported public API versions.
6. **Release candidates.** A `1.0.0-rc.N` artifact/container version may be built
   from the stable `1.0.0` source baseline: the artifact version carries the RC
   suffix while OpenAPI `info.version` and the intended supported contract remain
   `1.0.0`. An RC is not a supported release and must not be published or
   documented as one.

### Applications

The following applications use Calendar Versioning:

* `melodee-cli`
* `melodee-auth-ui`
* `melodee-admin-ui`
* `melodee-android-app`
* `meloamp`

1. **Format:** `YYYY.M.PATCH`, for example `2026.12.0` (first December 2026
   release), `2026.12.1` (a later December 2026 release) and `2027.1.0` (first
   January 2027 release).
2. **Unpadded month.** The month is written without a leading zero so the value
   remains a valid three-component package version for common parsers.
3. **PATCH starts at zero each calendar month** and increases for each subsequent
   release in that month.
4. **Versions are independent** of one another and of the API version. A client's
   release number says when it shipped, not which API contract it supports.
5. **The release date determines the version.** Do not assign a future release
   date or a precomputed version. Determine `YYYY.M` from the actual release
   month.
6. **API compatibility is declared separately.** Each application declares the
   supported API contract range and the required capabilities in its own release
   metadata (for example `supportedApiContract: ">=1.0.0 <2.0.0"` and a list of
   required capabilities). These declarations must not be inferred from the
   CalVer version.
7. **Android `versionCode` remains independently managed** and strictly
   monotonically increasing. It is never derived from, or replaced by, the CalVer
   `versionName`.
8. **Published applications preserve upgrade and release-history
   compatibility.** Existing package identities, signing keys, update channels
   and installer identities are retained. MeloAmp in particular must keep its
   published identity and release history while its displayed version moves to
   CalVer; the first CalVer release must sort above the version it replaces for
   the updater actually in use, and a published version must never be reused.

### Compatibility at the development-era boundary

Applications pinned to development-era contract revisions (`1.6.2`, `1.7.0`,
`1.8.0`) must explicitly adopt the `1.0.0` baseline: vendor the new artifact,
update the pinned digest/version, regenerate typed clients and re-run contract
and disposable live tests. They must not auto-select the numerically highest
version, reject the authoritative baseline merely because `1.0.0 < 1.8.0`, or add
a permanent arbitrary downgrade bypass. One reviewed transition pin per
application is acceptable; an open-ended "accept anything lower" rule is not.

## Single source and drift detection

* The root `VERSION` file is the human/release authority.
* Cargo workspace packages inherit `version.workspace = true`; no first-party
  package declares an independent version.
* The server runtime, health response, capabilities response, metrics and
  command-line `--version` derive from the compiled Cargo package version.
* The OpenAPI artifact's `info.version` and `PROVENANCE.json` record the release
  version, the artifact SHA-256 and the source development revision.
* `python3 scripts/release-version.py --check` (run by the `version` precheck)
  rejects drift between `VERSION`, Cargo metadata, `Cargo.lock`, OpenAPI,
  provenance, runtime derivation, container labels and primary documentation.
* `python3 scripts/release-version.py --tag <tag>` validates a stable or
  `-rc.N` release tag against `VERSION`.
* A release-baseline reset must show no functional wire-contract change; the
  comparison is checked in under `design/evidence/implementation/`.

## Consequences

* `1.0.0` is the authoritative first-release contract baseline; it is not a
  production approval or a publication event.
* Downstream applications gain a stable, unambiguous pin and an explicit
  migration instruction from development-era revisions.
* API contract changes become deliberate: additive changes advance MINOR,
  corrections advance PATCH, and incompatible behavior requires a MAJOR and a new
  URL major.
* Application release cadence is decoupled from the API and from other
  applications, while compatibility remains explicit and testable.
* Historical design and implementation evidence keeps the versions against which
  it was produced; this record does not rewrite it.

## References

* [API versioning and contract](../../../api/docs/api-versioning.md)
* [Downstream contract handoff](../../../api/docs/downstream-handoff.md)
* [Release process](../../../api/docs/release-process.md)
* [OpenAPI 1.8.0 → 1.0.0 comparison](../../../api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md)
