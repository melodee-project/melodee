---
id: ADR-0003
title: "Consolidate the four components into one repository"
status: Accepted
record_kind: decision
scope: platform
components:
  - repository
  - distribution
  - api
  - admin-ui
  - auth-ui
  - cli
categories:
  - repository-topology
  - distribution
  - versioning
summary: "One source repository now holds the API, Admin UI, Auth UI and CLI while each component keeps its own build, image and version scheme."
date_recorded: "2026-12-01"
date_proposed: null
date_accepted: "2026-12-01"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner acceptance recorded in the pre-migration root ADR 0003 (accepted by the owner, 2026-12-01) and in design/STATUS.md."
status_authority: "Project owner"
status_reference: "Owner acceptance recorded in the pre-migration root ADR 0003 (accepted by the owner, 2026-12-01)."
supersedes:
  - ADR-0001
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0001
  - ADR-0006
legacy_ids:
  - "design/adr/0003-single-repository-consolidation.md"
qualification: "Accepted decision; implementation is the repository consolidation itself. No separate production qualification is claimed by this record."
---

# ADR 0003 — Consolidate the four components into one repository

## 1. Context and problem statement

The API, Admin UI, Auth UI and CLI were four independent repositories plus this
distribution repository. Cross-component changes required coordinated commits and
release work in several repositories, while the distribution repository held only
deployment material and pinned tested component combinations. The owner decided
to change that topology. Without a consolidated source repository, contract,
documentation and acceptance changes would continue to span multiple independent
histories.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| One product with one integrated acceptance process | Owner decision recorded in the pre-migration ADR 0003 | A single repository is the source of truth for every component |
| The API is the sole authoritative contract | [AGENTS.md](../../AGENTS.md) contract authority section; [ADR-0016](0016-ecosystem-versioning.md) | One commit can update the API artifact and every consumer copy |
| Components remain independently buildable and deployable | [AGENTS.md](../../AGENTS.md) repository boundaries | The monorepo must not become an all-in-one runtime |
| A single repository quality gate | [README.md](README.md) and [AGENTS.md](../../AGENTS.md) | Root gate invokes each component gate rather than replacing it |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep four independent component repositories plus a distribution repository | Independent release cadence and small repositories | Cross-component changes are not atomic; contract and documentation drift; a distribution repository cannot enforce a single acceptance process | Replaced by this decision (recorded previously in [ADR-0001](0001-distribution.md)) |
| One all-in-one image and runtime | Simpler local start for a single appliance | Couples component lifecycles, weakens independent deployability and contradicts the accepted component boundaries | Rejected |
| One repository with one shared build workspace | Atomic changes | Forces unnecessary shared packages and a new workspace manager | Rejected; components keep their own build contexts |

## 4. Decision

- `api/`, `admin-ui/`, `auth-ui/` and `cli/` live in this repository and keep
  their own build contexts, container images, tests and version schemes (API
  SemVer; UI/CLI CalVer).
- `api/openapi/v1/openapi.json` is the sole authoritative contract artifact. The
  consumers keep byte-identical vendored copies, synchronised and drift-checked
  by `scripts/contracts.py`, so one commit can update the API and every consumer.
- The distribution, development stack, CI, website imports and documentation use
  repository-local sources only.
- One root quality gate (`make check` / `make check-ci`) invokes each component's
  own gate; component gates remain the detailed authority.
- Root tags (`v<SemVer>`) identify source baselines only and never publish
  images or releases. Component tags use `<component>-v<version>`.

## 5. Rationale

Atomic cross-component changes are the decisive benefit: a contract change can
update the API artifact, re-vendor consumer copies, regenerate bindings and
update acceptance evidence in one reviewed commit. A single history also makes
architectural governance enforceable in one place. The trade-off is a larger
repository, which is mitigated by path-filtered component CI jobs and by keeping
each component independently buildable.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0003-C01 | The API, Admin UI, Auth UI and CLI MUST live in this repository with their own build contexts and tests. | V01 |
| ADR-0003-C02 | `api/openapi/v1/openapi.json` MUST remain the only authoritative OpenAPI artifact; consumer copies MUST be byte-identical. | V02 |
| ADR-0003-C03 | The root quality gate MUST invoke every component gate and MUST NOT replace a component gate with a weaker aggregate check. | V03 |
| ADR-0003-C04 | The repository MUST NOT introduce an all-in-one runtime image, shared runtime, new orchestration layer or shared package without a recorded decision. | V04 |
| ADR-0003-C05 | Root tags MUST identify source baselines only and MUST NOT publish images or application releases. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- One repository, one commit history, one contract authority, one acceptance
  process; cross-component changes are atomic.
- The independent-review remediation backlog and historical review evidence stay
  private and outside this repository.

### Negative consequences and risks

- The repository is larger and CI uses path filters to keep component jobs
  focused.
- A single history makes a mistaken cross-component edit broader in scope; review
  and the component gates must compensate.

### Compatibility and product behavior

- Components remain independently deployable: no all-in-one image, no shared
  runtime, no new orchestration layer.
- Component version schemes and release identities are preserved; root tags do not
  change publication behavior.

## 8. Security, privacy and data integrity

- Consolidation does not move authentication, authorization or data ownership:
  the API remains authoritative for identity, sessions, catalog state and storage.
- Private security-review material and the remediation backlog remain outside this
  repository.
- No database or storage boundary changes as a result of the repository topology.

## 9. Performance, memory and operational implications

- CI uses path filters so a component change does not rebuild every component.
- A single root gate adds orchestration time but no runtime cost.
- Operators continue to deploy the same independently versioned images; the
  repository topology is not a runtime topology.

## 10. Implementation, migration and recovery

- The four component repositories were consolidated into this repository, the Git
  history was reset to establish the `v1.0.0` engineering baseline, and the
  superseded repositories were deleted.
- Component build contexts, container definitions, gates and version files moved
  with their components.
- Recovery from a mistaken consolidation is a repository/tag operation, not an
  application data migration; no application data is converted by this decision.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0003-C01 | Component gates run from the repository root | Every component gate executes and passes or reports its own gaps | `make check`; component workflows |
| V02 | ADR-0003-C02 | `python3 scripts/contracts.py check` | No drift between the authoritative artifact and vendored copies | Passed in the repository gate when clean |
| V03 | ADR-0003-C03 | Root gate review and `tests/test_root_gate.py` | Component failures fail the root gate; no reduced substitute | `make check` |
| V04 | ADR-0003-C04 | Architecture review of compose files and component builds | No all-in-one image or shared runtime is introduced | Review |
| V05 | ADR-0003-C05 | Release workflow review and `scripts/release-workflow-test.py` | Root tags do not publish images or releases | API release-workflow test |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Supersedes | [ADR-0001](0001-distribution.md) | Replaces the four-repository distribution model |
| Related | [ADR-0006](0006-flat-adr-directory-governance.md) | Establishes repository-wide ADR governance after consolidation |
| Requirement | [AGENTS.md](../../AGENTS.md) | Repository and component boundaries |
| Evidence | [design/STATUS.md](../STATUS.md) | Records the consolidation and subsequent governance work |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-01 | Accepted | Project owner | Owner acceptance recorded in the pre-migration root ADR 0003; the proposal date was not separately recorded |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It records the owner-authorized
consolidation decision. No unresolved question remains about the repository
topology; component-specific publication and production qualification remain
separate concerns outside this record.
