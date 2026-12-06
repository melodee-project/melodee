---
id: ADR-0045
title: "Product version tracks the API version"
status: Accepted
record_kind: decision
scope: platform
components:
  - distribution
  - api
categories:
  - versioning
  - governance
  - deployment
summary: "The root product/distribution SemVer version is always equal to the API component version; Admin UI, Auth UI and CLI keep independent CalVer build identities and the distribution lock records the exact compatible combination."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction, 2026-12-06 (SETUP-SERVER.md plan conversation, option B): tie the product version to the API version to remove confusing multi-track versioning before the first GHCR container release. The owner found the separate product baseline (1.0.0) versus API version (1.3.0) meaningless in practice because no product release had ever been declared."
status_authority: "Project owner"
status_reference: "Same direct owner instruction, 2026-12-06."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0016
related_adrs:
  - ADR-0003
  - ADR-0016
legacy_ids: []
qualification: "Implemented in the same change: root VERSION set to the API version, versions.lock.json distribution_version aligned, scripts/versions.py enforces root VERSION == api VERSION. adr.py check and versions.py check pass. No published artifact depended on the previous product label; no external client referenced it."
---

# ADR 0045 — Product version tracks the API version

## 1. Context and problem statement

The consolidated repository carried three parallel version tracks: a product
/distribution SemVer (`VERSION`, `versions.lock.json`
`distribution_version`), API component SemVer, and CalVer identities for the
Admin UI, Auth UI and CLI ([ADR-0016](0016-ecosystem-versioning.md)). The
product label was stamped `1.0.0` at consolidation and never revised, because
no product release had ever been declared while the API evolved (for example
to `1.3.0`). Operators and the product UI surfaced the API version
("Melodee server 1.3.0") beside a stale product label, which owners repeatedly
read as a contradiction.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| One number must mean "the Melodee version" | Owner instruction, 2026-12-06 | Product version equals the API version |
| Components keep independent build identities | [ADR-0016](0016-ecosystem-versioning.md); [ADR-0003](0003-single-repository-consolidation.md) | UI/CLI retain CalVer; unchanged |
| The exact shipped combination stays recorded | [ADR-0016](0016-ecosystem-versioning.md) | `versions.lock.json` remains the combination inventory |
| Consistency must be gated, not trusted | Repository policy | `scripts/versions.py` enforces the equality |
| No published artifact depended on the old label | This repository, `starter` lock | Changing the rule breaks nothing external |

## 3. Alternatives considered

The owner selected the direction directly (see front matter); the analysis
below records why the alternatives were not retained.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep three tracks; clarify display only | No record change | Persistent operator confusion; stale product label | Rejected by owner |
| Product version equals API version | One authoritative number; label follows the core service | One gate and record amendment | Selected |
| Single SemVer for all components (retire CalVer) | Maximum simplicity | Touches component gates, tags and metadata; CalVer carries release-month meaning | Rejected |

## 4. Decision

1. The root `VERSION` and `versions.lock.json` `distribution_version` are
   always equal to the API component's SemVer version.
2. `scripts/versions.py` fails when they differ; the product version therefore
   advances with every API release.
3. Admin UI, Auth UI and CLI keep their CalVer identities and release tags
   (`<component>-v<version>`); they are internal build identities, not the
   product version.
4. `versions.lock.json` remains the record of the exact compatible component
   combination for any distribution status.
5. Root product tags are `v<SemVer>` using the (now API-equal) product
   version. `1.0.0` is retained in history as the consolidation baseline
   label; it is not a qualified release and is not reproduced as a rule.

## 5. Rationale

The API is the authoritative core of the product; every externally visible
behavior change originates there. A product label that never moved while the
core evolved provided no information and created a second, contradictory
"version" in operators' minds. Tying the label to the core keeps one number
without collapsing component identities that still release on their own
cadence.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0045-C01 | Root `VERSION` MUST equal the API component `VERSION`; `distribution_version` MUST equal root `VERSION`. | V01 |
| ADR-0045-C02 | Component CalVer identities and `<component>-v<version>` tags MUST be unaffected by the product-version rule. | V02 |

## 7. Consequences and trade-offs

### Positive consequences

- One number means "the Melodee version" for operators, UI footers and tags.
- The product label can no longer go stale while the core evolves.

### Negative consequences and risks

- Every API release implies a product version change; this is intentional and
  matches operator expectations.
- The product version no longer distinguishes "same API, different UI bundle"
  combinations; the lock file provides that detail.

### Compatibility and product behavior

- No contract, image, data or client change. Historical references to product
  `1.0.0` (root tag `v1.0.0`, consolidation prose) remain accurate as history.
- `design/RELEASE.md` prose updated in the same change.

## 8. Security, privacy and data integrity

No effect. Version metadata only.

## 9. Performance, memory and operational implications

None.

## 10. Implementation, migration and recovery

Same change: root `VERSION` set to `1.3.0`; `versions.lock.json`
`distribution_version` set to `1.3.0`; `scripts/versions.py` gate extended;
`design/RELEASE.md` prose updated; this record and the index added. No data,
contract or image migration. Recovery is a normal revert of the version files.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0045-C01 | `python3 scripts/versions.py check` | PASS with product == API version | Passed in this change |
| V02 | ADR-0045-C02 | `python3 scripts/versions.py check`; component gates | Component versions unchanged and passing | Passed in this change |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Adds the product-label rule to the API-SemVer/CalVer scheme; component rules unchanged. |
| Related | [ADR-0003](0003-single-repository-consolidation.md) | Consolidation introduced the product label this record retires as a rule. |
| Related | [design/RELEASE.md](../RELEASE.md) | Distribution release policy, updated in the same change. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed and Accepted | Project owner | Direct owner instruction recorded in front matter (`decision_reference`); no supersession history. |

## 14. As-built reconstruction and outstanding decisions

None. This record authorizes a new rule; it does not reconstruct history.