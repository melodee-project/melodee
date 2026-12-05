---
id: ADR-0016
title: "Ecosystem release versioning"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - admin-ui
  - auth-ui
  - cli
  - distribution
categories:
  - versioning
  - release
  - contracts
summary: "Semantic Versioning for the API baseline and Calendar Versioning for applications, with API compatibility declared separately."
date_recorded: "2026-11-30"
date_proposed: null
date_accepted: "2026-11-30"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0023
  - ADR-0031
  - ADR-0037
legacy_ids:
  - "api/0010"
  - "design/adr/api/0010-ecosystem-versioning.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0016. It supersedes the unversioned pre-contract scaffolding and the development-era OpenAPI revision series as recorded in the original body."
---

# ADR 0016 — Ecosystem release versioning

## 1. Context and problem statement

`melodee-api` implemented the Canonical Music Architecture backend while its HTTP
contract was revised repeatedly as development proceeded. Those revisions were
internal engineering revisions (`1.6.2`, `1.7.0`, `1.8.0` and earlier). None was
published as a supported public API version: the repository has no API release
tags, no published container image and no GitHub release for them. The sole tag
is `design-v0.2.0`, which identifies the design package, not an application or
API release.

Before downstream applications integrate, the ecosystem needs one release
baseline and one versioning rule that both the API and its clients can implement
without inventing a compatibility exception. The completed `1.8.0` contract
revision is numerically higher than `1.0.0`, so a naive "latest semantic version"
rule would wrongly keep clients on an unreleased development revision.

This record is dated 2026-11-30 (decision register D38). It supersedes the
unversioned pre-contract server scaffolding (`0.0.0`) and the implicit
development-era OpenAPI revision series (`1.0.1` through `1.8.0`). It is a legacy
record migrated to the flat ADR repository; its original approval authority was
not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| One release baseline and one versioning rule for the API and its clients | Recorded context in this ADR | The API uses SemVer with a single `1.0.0` baseline |
| Development-era revisions must not become public versions | Recorded context and decision in this ADR | `1.0.1`–`1.8.0` stay history, never supported versions |
| A naive "latest semantic version" rule must not select an unreleased revision | Recorded context in this ADR | Clients must adopt the baseline explicitly, not by numeric maximum |
| Applications release independently of the API and of each other | Recorded decision in this ADR | Applications use CalVer independent of the API contract |
| API compatibility must remain explicit and testable | Recorded decision in this ADR | Each application declares its supported API contract and required capabilities |
| One version value across the source tree | Recorded decision and drift-detection section in this ADR | `VERSION`, Cargo metadata, OpenAPI and provenance are checked for drift |
| Published application identity and upgrade history must be preserved | Recorded decision in this ADR | Package identities, signing keys and update channels are retained; versions are never reused |
| Additive changes must not break existing clients | Recorded decision in this ADR; [ADR-0008](0008-headless-services-and-storage-boundary.md) | MINOR for additions, PATCH for corrections, MAJOR plus a new URL major for breaks |

## 3. Alternatives considered

The original record states its decision and consequences directly; it does not
tabulate options. The alternatives below are the ones its recorded context and
decision text exclude, with dispositions attributed to the recorded decision.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Treat the numerically highest semantic version (`1.8.0`) as the supported API | No transition work; monotonic expectation | `1.8.0` was never published or supported; a naive maximum keeps clients on an unreleased revision | Rejected: the explicit `1.0.0` baseline is authoritative |
| Publish the development-era revision series as public API versions | Continuous numbering from existing artifacts | Represents internal engineering revisions as supported releases; contradicts the release history | Rejected: those revisions remain history |
| Use Calendar Versioning for the API as well as applications | One scheme across the ecosystem | Says nothing about contract compatibility; API changes need SemVer semantics | Rejected: API uses SemVer |
| Infer an application's supported API contract from its CalVer version | No separate declaration needed | CalVer says when a client shipped, not which contract it supports | Rejected: compatibility is declared separately |
| SemVer for the API with a `1.0.0` baseline and CalVer for applications, with declared compatibility | One baseline, independent cadence, explicit compatibility | Requires a reviewed transition pin per application and drift detection | Selected |

## 4. Decision

### `melodee-api`

1. **Semantic Versioning.** The API service and its native contract are released
   together under `MAJOR.MINOR.PATCH`. `VERSION`, the Cargo workspace version,
   the package version and OpenAPI `info.version` are the same value.
2. **First official baseline is `1.0.0`.** It is the first release baseline for
   the API and the server application.
3. **After the first official release:**
   - `PATCH` — backward-compatible corrections (documentation, metadata,
     implementation fixes that do not change observable contract behavior).
   - `MINOR` — backward-compatible additions (new optional fields, operations or
     request parameters that do not break existing clients).
   - `MAJOR` — breaking API contract changes (removed operations, incompatible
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

The following applications use Calendar Versioning: `melodee-cli`,
`melodee-auth-ui`, `melodee-admin-ui`, `melodee-android-app` and `meloamp`.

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
   required capabilities). These declarations must not be inferred from the CalVer
   version.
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
update the pinned digest/version, regenerate typed clients and re-run contract and
disposable live tests. They must not auto-select the numerically highest version,
reject the authoritative baseline merely because `1.0.0 < 1.8.0`, or add a
permanent arbitrary downgrade bypass. One reviewed transition pin per application
is acceptable; an open-ended "accept anything lower" rule is not.

### Single source and drift detection

- The root `VERSION` file is the human/release authority.
- Cargo workspace packages inherit `version.workspace = true`; no first-party
  package declares an independent version.
- The server runtime, health response, capabilities response, metrics and
  command-line `--version` derive from the compiled Cargo package version.
- The OpenAPI artifact's `info.version` and `PROVENANCE.json` record the release
  version, the artifact SHA-256 and the source development revision.
- `python3 scripts/release-version.py --check` (run by the `version` precheck)
  rejects drift between `VERSION`, Cargo metadata, `Cargo.lock`, OpenAPI,
  provenance, runtime derivation, container labels and primary documentation.
- `python3 scripts/release-version.py --tag <tag>` validates a stable or `-rc.N`
  release tag against `VERSION`.
- A release-baseline reset must show no functional wire-contract change; the
  comparison is checked in under `design/evidence/implementation/`.

## 5. Rationale

Recorded rationale, taken from the context: the HTTP contract was revised
repeatedly as development proceeded, those revisions were internal engineering
revisions never published as supported versions, the repository has no API
release tags, published container image or GitHub release for them, and the sole
tag `design-v0.2.0` identifies the design package rather than an application or
API release. Downstream applications therefore need one baseline and one rule,
and the numerically higher `1.8.0` would mislead a naive latest-version rule.

Inferred from the recorded decision text: SemVer is what lets a client reason
about compatibility from the version itself, while CalVer is what lets
applications ship on their own cadence without pretending to describe the
contract. Declaring the supported contract separately is the only way to make
compatibility testable when the version no longer encodes it. Drift detection is
required because several artifacts (`VERSION`, Cargo metadata, OpenAPI,
provenance, container labels, docs) would otherwise diverge silently.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0016-C01 | The API MUST use SemVer `MAJOR.MINOR.PATCH`, and `VERSION`, the Cargo workspace version, the package version and OpenAPI `info.version` MUST be the same value. | V01 |
| ADR-0016-C02 | `1.0.0` MUST be the first official API and server release baseline. | V02 |
| ADR-0016-C03 | API changes MUST be classified: PATCH for backward-compatible corrections, MINOR for backward-compatible additions, MAJOR for breaking contract changes. | V02 |
| ADR-0016-C04 | The `/api/v1` namespace MUST be preserved; a breaking change MUST require a new URL major, and published operations MUST NOT be removed or redefined in place. | V03 |
| ADR-0016-C05 | Development-era revisions (`1.0.1`–`1.8.0`) MUST remain history and MUST NOT be presented as supported public API versions. | V04 |
| ADR-0016-C06 | An `-rc.N` artifact MAY be built from the stable baseline, but its OpenAPI `info.version` (and supported contract) MUST remain `1.0.0`, and an RC MUST NOT be published or documented as a supported release. | V04 |
| ADR-0016-C07 | Applications MUST use CalVer `YYYY.M.PATCH` with an unpadded month and PATCH starting at zero each month. | V05 |
| ADR-0016-C08 | Application versions MUST be independent of each other and of the API, and MUST be determined by the actual release date. | V05 |
| ADR-0016-C09 | Each application MUST declare its supported API contract range and required capabilities separately; these MUST NOT be inferred from the CalVer version. | V06 |
| ADR-0016-C10 | Android `versionCode` MUST remain independently managed, strictly monotonic, and MUST NOT be derived from or replaced by the CalVer `versionName`. | V07 |
| ADR-0016-C11 | Published applications MUST retain package identities, signing keys, update channels and installer identities; MeloAmp MUST keep its published identity and release history, and a published version MUST NOT be reused. | V07 |
| ADR-0016-C12 | Development-era-pinned applications MUST adopt the `1.0.0` baseline explicitly, without auto-selecting the highest version, rejecting `1.0.0` for being numerically lower, or adding a permanent downgrade bypass. | V06 |
| ADR-0016-C13 | Version drift across `VERSION`, Cargo metadata, `Cargo.lock`, OpenAPI, provenance, runtime derivation, container labels and primary documentation MUST fail the `version` precheck. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- `1.0.0` is the authoritative first-release contract baseline with one clear
  version value across the source tree.
- Downstream applications gain a stable, unambiguous pin and an explicit
  migration instruction from development-era revisions.
- API contract changes become deliberate: additive changes advance MINOR,
  corrections advance PATCH, and incompatible behavior requires a MAJOR and a new
  URL major.
- Application release cadence is decoupled from the API and from other
  applications, while compatibility remains explicit and testable.
- Historical design and implementation evidence keeps the versions against which
  it was produced; this record does not rewrite it.

### Negative consequences and risks

- `1.0.0` being numerically lower than `1.8.0` creates a transition hazard; the
  rule forbids a permanent downgrade bypass, so each application needs one
  reviewed transition pin.
- Two versioning schemes mean engineers must know which scheme applies to the
  artifact they are changing.
- Declared compatibility can drift from actual behavior unless the contract and
  live tests are re-run.
- Drift detection covers many artifacts and will fail builds for documentation
  and label inconsistencies, which is intentional but adds maintenance work.
- An RC is deliberately not a supported release, so RC-based early access must
  not be presented as a release.

### Compatibility and product behavior

The decision defines the compatibility contract for the whole ecosystem. The
`/api/v1` namespace is preserved, so no published operation disappears in place.
Development-era pinned applications must adopt the baseline through one reviewed
transition pin. Applications declare `supportedApiContract` and their required
capabilities rather than deriving them from CalVer. A root release tag remains a
source baseline, not a publication or production qualification.

## 8. Security, privacy and data integrity

The decision is about release integrity. One version value across `VERSION`,
Cargo metadata, OpenAPI, provenance, runtime and container labels prevents a
supply-chain mismatch where a deployed artifact claims a version it does not
contain. `PROVENANCE.json` records the artifact SHA-256 and source development
revision, which makes a release traceable. Published package identities and
signing keys are preserved so an upgrade cannot be spoofed by a competing
identity. RC handling prevents a pre-release artifact from being presented as
supported. The record involves no credential handling and changes no
authentication behavior.

## 9. Performance, memory and operational implications

No performance target is recorded. The `version` precheck and
`scripts/release-version.py` are deterministic local checks over repository
metadata, so their cost is negligible and they add no runtime behavior. The
release-baseline reset requires a wire-contract comparison checked in under
`design/evidence/implementation/`, which is a review obligation rather than a
performance one. Operationally, the decision requires the release process to
determine CalVer from the actual release month, which prevents precomputed or
future-dated versions.

## 10. Implementation, migration and recovery

Implementation must wire the single version source through `VERSION`, Cargo
workspace inheritance, runtime responses, OpenAPI `info.version`,
`PROVENANCE.json`, container labels and documentation, and add the `version`
precheck. References are
[api/docs/api-versioning.md](../../api/docs/api-versioning.md),
[api/docs/downstream-handoff.md](../../api/docs/downstream-handoff.md) and
[api/docs/release-process.md](../../api/docs/release-process.md).

Migration at the development-era boundary is explicit per application: vendor the
new artifact, update the pinned digest or version, regenerate typed clients and
re-run contract and disposable live tests. The `1.8.0` → `1.0.0` comparison is
recorded at
[api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md](../../api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md).
Rollback is a re-pin to the previously reviewed artifact, not an open-ended
"accept anything lower" rule. This record was migrated on 2026-12-05 with its
substance unchanged; recovery of the pre-migration document is a Git operation on
the migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0016-C01 | `python3 scripts/release-version.py --check` as the `version` precheck | `VERSION`, Cargo metadata, `Cargo.lock`, OpenAPI, provenance, runtime, labels and docs agree | Planned; check named in the source record |
| V02 | ADR-0016-C02, C03 | Release review of the change classification against the SemVer rules | `1.0.0` is the baseline and each change is classified consistently | Review; planned |
| V03 | ADR-0016-C04 | Contract diff review for a major change and route-table comparison | `/api/v1` is preserved and no published operation is removed or redefined in place | Planned |
| V04 | ADR-0016-C05, C06 | Release-artifact and documentation review, including an RC artifact | Development-era revisions are not presented as supported; the RC keeps `info.version` `1.0.0` and is not published as supported | Review; planned |
| V05 | ADR-0016-C07, C08 | Application version review against actual release dates | CalVer is `YYYY.M.PATCH`, unpadded, independent and date-derived | Review; planned |
| V06 | ADR-0016-C09, C12 | Application release metadata review and transition-pin review | Compatibility is declared explicitly; each development-era pin is adopted through one reviewed transition | Review; planned |
| V07 | ADR-0016-C10, C11 | Android `versionCode` review and updater/identity check for published applications | `versionCode` is monotonic and independent; identities and signing keys are retained; no version is reused | Review; planned |
| V08 | ADR-0016-C13 | `release-version.py --tag <tag>` and drift-injection check | Tag validation passes for stable and `-rc.N` tags; injected drift fails the precheck | Planned; check named in the source record |

The original record cites no numbered validation or acceptance register entries;
it names the release-version checks and the checked-in contract comparison as its
verification method. Those checks are recorded here as named tooling; this
migration did not execute them.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0023](0023-dynamic-playlist-interchange.md) | Proposed interchange formats extend the contract; additive v1 operations and re-vendoring apply |
| Related | [ADR-0031](0031-generated-operation-catalog.md) | CLI operation catalog pins the versioned OpenAPI artifact |
| Related | [ADR-0037](0037-release-versioning.md) | Auth UI CalVer and separate contract declaration refine this record |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Independent application releases require versioned contracts |
| Requirement | [api/docs/api-versioning.md](../../api/docs/api-versioning.md) | API versioning and contract documentation |
| Requirement | [api/docs/downstream-handoff.md](../../api/docs/downstream-handoff.md) | Downstream contract handoff |
| Requirement | [api/docs/release-process.md](../../api/docs/release-process.md) | Release process |
| Evidence | [api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md](../../api/design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md) | OpenAPI `1.8.0` → `1.0.0` comparison named by the source record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Decision register D38 |
| 2026-11-30 | Accepted | Not preserved | The original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0016 |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. It supersedes the unversioned pre-contract server
scaffolding (`0.0.0`) and the implicit development-era OpenAPI revision series
(`1.0.1` through `1.8.0`) as recorded in its body; those were not separate ADR
records, so no `supersedes` ADR relationship is asserted. The missing original
approval provenance requires a separate owner confirmation or durable approval
artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted versioning
direction. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0016).
- Applications pinned to development-era revisions still need their reviewed
  transition pins.
- Whether an older URL major remains served after a newer major exists is
  explicitly deferred to a separate support decision at that time.
- The release-version checks and the checked-in contract comparison are named
  tooling; this migration did not run them.
