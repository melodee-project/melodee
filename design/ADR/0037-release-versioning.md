---
id: ADR-0037
title: "CalVer release versioning and contract declaration"
status: Accepted
record_kind: decision
scope: component
components:
  - auth-ui
categories:
  - auth-ui
  - versioning
  - release
  - contracts
summary: "The Auth UI uses CalVer, declares its supported API contract separately and keeps release metadata, provenance and container labels consistent."
date_recorded: "2026-12-05"
date_proposed: null
date_accepted: null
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
refines:
  - ADR-0016
related_adrs:
  - ADR-0016
  - ADR-0035
legacy_ids:
  - auth-ui/0006
  - design/adr/auth-ui/0006-release-versioning.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0037. Historical status is preserved."
---

# ADR 0037 — CalVer release versioning and contract declaration

## 1. Context and problem statement

The Melodee ecosystem separates API Semantic Versioning from application Calendar
Versioning. The Auth UI is an application component on the CalVer track, and its
release number therefore says nothing about which API contract it supports. The
legacy record describes an accepted local implementation of ecosystem ADR 0010
(the canonical ecosystem-versioning relationship is recorded as
[ADR-0016](0016-ecosystem-versioning.md)) and identifies three failure modes: the
UI must not infer API compatibility from its own release number, must not choose
the numerically highest OpenAPI version, and must not publish a future release
date.

Without a separate contract declaration, a UI release could appear compatible
with an API it was never built against. Without consistent version metadata, the
package, lockfile, build-time footer, runtime `/version.json` and container labels
could disagree. The decision establishes CalVer formatting, a release-candidate
convention, an explicit API contract range and capability list, and fail-closed
consistency checks.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The ecosystem separates API Semantic Versioning from application Calendar Versioning | Legacy record, `design/adr/auth-ui/0006-release-versioning.md`; [ADR-0016](0016-ecosystem-versioning.md) | The Auth UI uses CalVer and cannot infer API compatibility from its own version |
| Application releases use `YYYY.M.PATCH` with an unpadded month and a patch sequence starting at zero each month | Legacy record | Fixes the version format unambiguously |
| Until an actual release date is authorized, the version carries an `-rc.N` suffix, currently `2026.11.0-rc.0`; no release date is assigned | Legacy record | Prevents publishing a future date and marks the release as a candidate |
| The supported API contract and required capabilities are declared separately in `release-metadata.json` (`>=1.0.0 <2.0.0` plus the capability list) | Legacy record; [ADR-0035](0035-contract-verification.md) | API compatibility is an explicit declaration, not a numeric inference |
| `VERSION` is the human/release authority, and `package.json`, `package-lock.json`, `release-metadata.json`, the build-time footer, `/version.json` and OCI labels must agree | Legacy record | All release surfaces must report the same version |
| `npm run version:check` enforces version agreement | Legacy record | Drift fails closed |
| Contract provenance is recorded in `contracts/openapi/PROVENANCE.json` and checked against the release metadata | Legacy record | Contract origin is auditable and consistent with the declared range |
| Release candidates are built locally with labels and emitted version metadata but are never tagged, pushed, published or deployed by automation in this repository | Legacy record | Automation has no publication authority |
| A stable release changes `-rc.N` to the actual `YYYY.M.PATCH` only when the owner authorizes the actual release date | Legacy record | Releasing is an owner-authorized lifecycle event |

## 3. Alternatives considered

The legacy record states the selected versioning and declaration model and its
prohibitions but does not tabulate alternatives. The following comparison is
reconstructed from those prohibitions; it does not attribute additional owner
rationale.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| CalVer `YYYY.M.PATCH` with an `-rc.N` candidate suffix, plus a separate API contract range and capability declaration | Independent application cadence; API compatibility is explicit; no future date is claimed | Requires version-consistency checks and a separate contract declaration to maintain | Selected; recorded as accepted local implementation |
| Infer API compatibility from the Auth UI's own release number | No separate metadata | The application CalVer number has no relationship to API SemVer; compatibility claims would be false | Rejected by the recorded prohibition |
| Select the numerically highest available OpenAPI version | Simple rule | Highest is not necessarily compatible or intended; it bypasses the declared range and capabilities | Rejected by the recorded prohibition |
| Publish a planned future release date in the version | Communicates a schedule early | Claims a release date the owner has not authorized | Rejected by the recorded prohibition and the `-rc.N` convention |
| Let automation tag, push, publish or deploy release candidates | Faster delivery pipeline | Removes the owner-authorized release gate and the independent review point | Rejected by the recorded no-automation rule |
| Declare API compatibility only in prose documentation | Flexible wording | Not machine-checkable and drifts from the actual build metadata | Not selected; the record requires `release-metadata.json` |

## 4. Decision

The accepted local implementation, preserved from the legacy record, is that:

1. Application releases use `YYYY.M.PATCH` with an unpadded month and a patch
   sequence starting at zero each month.
2. Until an actual release date is authorized, the version carries an `-rc.N`
   suffix: currently `2026.11.0-rc.0`. No release date is assigned.
3. The supported API contract and required capabilities are declared separately
   in `release-metadata.json` (`>=1.0.0 <2.0.0` plus the capability list).
4. `VERSION` is the human/release authority, and `package.json`,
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

The decision does not change the API's own Semantic Versioning or the contract
authority; it declares how the Auth UI relates to that contract. The current
declared range is `>=1.0.0 <2.0.0`.

## 5. Rationale

The rationale is implicit in the recorded decision and its prohibitions.
Inferred from the recorded decision text: an application CalVer number is a release
identity, not an API compatibility statement, so compatibility must be declared
separately and machine-checkably. A declared range plus capability list prevents
the UI from silently adopting an incompatible API merely because that API version
is numerically higher. Keeping the version at `-rc.N` until the owner authorizes a
date avoids announcing a future release that does not exist. Making `VERSION` the
authority and requiring every other surface to agree prevents contradictory
release claims across the package, lockfile, metadata, footer, runtime endpoint and
container labels. Recording provenance separately keeps the pinned contract's
origin auditable. Prohibiting automated tagging, pushing, publishing and deployment
preserves the owner-authorized release gate.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0037-C01 | Application releases MUST use `YYYY.M.PATCH` with an unpadded month and a patch sequence starting at zero each month. | V01 |
| ADR-0037-C02 | Until the owner authorizes an actual release date, the version MUST carry an `-rc.N` suffix (currently `2026.11.0-rc.0`), and no release date may be assigned. | V03 |
| ADR-0037-C03 | The supported API contract and required capabilities MUST be declared separately in `release-metadata.json` as the range `>=1.0.0 <2.0.0` plus the capability list. | V02 |
| ADR-0037-C04 | `VERSION` MUST remain the human/release authority, and `package.json`, `package-lock.json`, `release-metadata.json`, the build-time footer, `/version.json` and OCI labels MUST agree; `npm run version:check` MUST enforce this. | V01 |
| ADR-0037-C05 | Contract provenance MUST be recorded in `contracts/openapi/PROVENANCE.json` and checked against the release metadata. | V02 |
| ADR-0037-C06 | Release candidates MAY be built locally with labels and emitted version metadata, but automation in this repository MUST NOT tag, push, publish or deploy them. | V04 |
| ADR-0037-C07 | A stable release MUST change `-rc.N` to the actual `YYYY.M.PATCH` only when the owner authorizes the actual release date. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- The application version does not claim API compatibility; the declared range and
  capability list do.
- The first dashboard/UI release can move independently of the API and sibling
  applications.
- Version checks fail closed on drift between the package, lockfile, metadata,
  runtime reporting and container labels.
- Contract provenance and release metadata stay consistent and auditable.
- No future release date is published before the owner authorizes one.

### Negative consequences and risks

- Every release surface must be updated together, and an incomplete update fails
  the version check.
- The contract range and capability list require maintenance whenever the
  supported API changes.
- Keeping an `-rc.N` suffix means the current version is explicitly not a stable
  release, which limits claims that can be made about it.
- The prohibition on automated publication leaves tagging, pushing, publishing and
  deployment as owner-authorized manual steps.

### Compatibility and product behavior

The decision changes release metadata and version reporting, not runtime API
behavior. It ensures that consumers read API compatibility from the declared range
and capabilities rather than from the application version. The current version
remains `2026.11.0-rc.0` with no assigned release date. A stable release is a
separate, owner-authorized event.

## 8. Security, privacy and data integrity

The decision is primarily about release integrity. Requiring all version surfaces
to agree and failing closed on drift prevents a build from reporting a version or
contract it does not actually contain. Recording contract provenance in
`contracts/openapi/PROVENANCE.json` and checking it against the release metadata
preserves the chain between the pinned contract and the declared compatibility
range. Prohibiting automated tagging, pushing, publishing and deployment keeps a
human owner authorization in the release path and prevents an unattended process
from publishing an unqualified candidate. The record involves no credentials,
personal data or stored user data; its security relevance is the integrity of
release and contract metadata.

## 9. Performance, memory and operational implications

`npm run version:check` adds a fast local consistency check over version and
metadata files; it does not affect application runtime performance. The record
states no performance target and preserves no measurement. Operationally, release
candidates are built locally, which keeps publication and deployment out of
automation and requires the owner to authorize a stable release date. The
`/version.json` endpoint and OCI labels make the running version observable, and
their required agreement with `VERSION` prevents operational confusion during
rollout or rollback.

## 10. Implementation, migration and recovery

Implementation updates `VERSION`, `package.json`, `package-lock.json`,
`release-metadata.json`, the build-time footer, `/version.json` and OCI labels
together, adds or maintains `contracts/openapi/PROVENANCE.json`, and enforces the
agreement with `npm run version:check`. The release metadata declares the API range
`>=1.0.0 <2.0.0` and the required capability list. Release candidates are built
locally with labels and emitted version metadata but are not tagged, pushed,
published or deployed by automation. A stable release requires an owner-authorized
date and changes the `-rc.N` suffix to the actual `YYYY.M.PATCH`. No data migration
is involved. Recovery from a metadata mistake is a Git revert and a rebuild of the
candidate; a published stable release is not reversible by automation because
automation has no publication authority.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0037-C01, C04 | Run `npm run version:check` and inspect `VERSION`, `package.json`, `package-lock.json`, `release-metadata.json`, the build-time footer, `/version.json` and OCI labels | All surfaces agree and the CalVer format is correct | Recorded — the check is specified as enforcement; execution evidence not preserved |
| V02 | ADR-0037-C03, C05 | Compare `release-metadata.json` with `contracts/openapi/PROVENANCE.json` and the pinned contract range/capabilities | The declared range and capabilities match the provenance and pinned contract | Recorded — no executed evidence preserved |
| V03 | ADR-0037-C02, C07 | Review the current version and release authorization record | The version remains `-rc.N` with no release date until the owner authorizes a date | Recorded — owner authorization is a gated lifecycle event |
| V04 | ADR-0037-C06 | Inspect automation and release scripts for tagging, pushing, publishing or deployment of candidates | Automation performs none of those actions | Recorded — no executed evidence preserved |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Adds the component-level CalVer and contract-declaration detail within the ecosystem versioning decision without overriding it |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Defines the ecosystem separation of API SemVer from application CalVer that this record applies |
| Related | [ADR-0035](0035-contract-verification.md) | The declared API range and capability list must match the pinned OpenAPI artifact and its provenance |
| Related requirement | API contract range `>=1.0.0 <2.0.0` and capability list in `release-metadata.json` | The current declared compatibility envelope for this component |
| Evidence | `contracts/openapi/PROVENANCE.json` | Records contract provenance and is checked against the release metadata |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Unknown (pre-migration) | Accepted local implementation of ecosystem ADR 0010 (legacy state) | Not preserved | The legacy record states an accepted local implementation; it does not record the original approval date, decision authority or approval reference. The status is preserved as Accepted without reapproval. |
| 2026-12-05 | Recorded and migrated into the flat ADR repository | Owner instruction for the architectural governance remediation, 2026-12-05 | `date_recorded`; recorded in `design/evidence/adr-migration/OWNER-DECISION.md`; approval gap tracked as exception LEGACY-APPROVAL-0037. No acceptance date or decision authority is inferred. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a migrated legacy decision whose
substance and historical status are preserved. Outstanding items are the missing
original approval provenance (exception LEGACY-APPROVAL-0037), the owner's
authorization of an actual release date (the version remains `2026.11.0-rc.0` with
no assigned date), and execution evidence for `npm run version:check` and the
provenance/metadata comparison. The legacy record does not report a stable release
or a completed release qualification.
