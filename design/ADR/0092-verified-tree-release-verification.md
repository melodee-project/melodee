---
id: ADR-0092
title: "Release verification by verified tree and change scope"
status: Accepted
record_kind: decision
scope: "platform"
components:
  - "distribution"
  - "repository"
  - "api"
  - "admin-ui"
  - "auth-ui"
  - "cli"
categories:
  - "governance"
  - "release"
  - "quality-gate"
  - "ci"
summary: "Verify each candidate tree once through an aggregate gate, scope component checks to affected changes, and generate lock-digest PRs deterministically while preserving owner approval and fail-closed verification."
date_recorded: "2026-12-16"
date_proposed: "2026-12-16"
date_accepted: "2026-12-16"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-16 session after reviewing Proposed ADR-0092: 'accepted'."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-16 session after reviewing Proposed ADR-0092: 'accepted'."
supersedes: []
superseded_by: []
amends:
  - ADR-0075
amended_by: []
refines: []
related_adrs:
  - ADR-0006
  - ADR-0016
  - ADR-0037
  - ADR-0045
  - ADR-0075
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-16. Aggregate PR gate, fail-closed change scoping, trusted verified-tree reuse, deterministic lock PR tooling and the ADR-0075 amendment are implemented and covered by local tests (tests/test_ci_scope.py, tests/test_verify_verified_tree.py, tests/test_release_lock.py, tests/test_ci_hardening.py). Live GitHub-hosted release dry-run evidence (V05) and owner branch-protection/required-check settings remain pending."
---

# ADR 0092 — Release verification by verified tree and change scope

## 1. Context and problem statement

Release 1.12.0 was published and deployed on 2026-12-16. The two pull requests
that actually prepared and completed that release — #78 (release source) and #79
(pin the published image digests) — produced **29 GitHub Actions workflow runs**
created that day:

- **22 runs** for PR #78 and tag `v1.12.0`: 14 `pull_request` runs (two PR heads ×
  7 workflows), 7 `push` runs on merge commit `8779810`, and 1 `release-verify`
  run on tag `v1.12.0`;
- **6 runs** for PR #79: 3 `pull_request` runs and 3 `push` runs on merge commit
  `388b8b0`;
- **1 run** for the manual `publish-images` dispatch.

Of those 29 runs, 10 were full or partial re-verification of a tree that had
already been verified on the pull request: merge commit `8779810` has tree
`e833ef0170e681f1152236fe941ff3bd3c79d4a4`, exactly the tree of verified PR head
`7aa1922`, and merge commit `388b8b0` has tree
`aa3d21b13bff7a262e1d5eead4bdcfb84bc581d4`, exactly the tree of verified PR head
`41c2e3b`. The `release-verify` tag run and the owner-directed `publish-images`
run are separate post-merge/post-tag requirements, not duplicates.

Four mechanisms inflate the run count:

1. **Workflow fan-out per event.** Seven independent workflows run on each PR
   push (API, Admin UI, Auth UI, CLI, distribution, website and analysis).
   Contract re-vendor changes touch generated files under every consumer
   (`api/openapi/**`, `admin-ui/**`, `auth-ui/**`, `cli/**`), so every component
   workflow runs even when its source/build/test inputs did not otherwise change.
2. **Duplicate verification after merge.** ADR-0075 currently requires every
   workflow run whose head commit is the release commit to conclude successfully.
   This has been implemented as re-running the full workflow matrix on the merge
   commit even when the merge commit’s tree is byte-identical to the already
   verified PR head.
3. **The publication lock PR runs generic PR workflows.** PR #79 changed only
   `versions.lock.json`, yet triggered distribution, website and analysis runs.
   The digests are also transcribed from the publication artifact into a manual
   follow-up PR.
4. **A flaky test genuinely required a second PR head.** The first PR #78 API run
   failed on a timing-dependent `pg_stat_database` transaction-count assertion;
   the test was fixed in `7aa1922`. That extra cycle was necessary to correct a
   real test defect, but the fan-out multiplied its cost by seven workflows.

The release itself remained safe and verifiable. The problem is that the current
implementation confuses **running every workflow on every commit** with
**verifying the exact content being released**, producing noise, duplicated
compute and operator fatigue that can obscure real failures. Without a decision,
every release will repeat this fan-out.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Owner approval evidence MUST precede any release mutation | [ADR-0075](0075-release-approval-evidence-and-complete-check-verification.md) C01–C04, [AGENTS.md](../../AGENTS.md) | Approval semantics remain unchanged; this decision only changes how verification evidence is reused |
| A release is complete only when all required verification for the exact release tree has succeeded | [ADR-0075](0075-release-approval-evidence-and-complete-check-verification.md) C05–C07 | Exact-tree verification must be provable; no required check may be dropped or silently skipped |
| Red failures MUST be fixed at cause; no retry-until-green, allowlisting or suppression | [ADR-0075](0075-release-approval-evidence-and-complete-check-verification.md) C08, [AGENTS.md](../../AGENTS.md) | This decision may not replace verification with automatic reruns or branch-protection bypass |
| Root tags are source baselines, not publication or qualification; images publish only on explicit owner direction | [AGENTS.md](../../AGENTS.md), [design/RELEASE.md](../RELEASE.md) | Publication remains owner-directed; lock generation must still flow through review |
| PR feedback must arrive before merge and required component gates remain authoritative | `.github/workflows/`, [AGENTS.md](../../AGENTS.md) | Scoping must preserve full component gates for source/build/test changes and fail closed on unknown paths |
| Release image references MUST use registry-confirmed multi-arch index digests, never guessed values | [design/RELEASE.md](../RELEASE.md), [versions.lock.json](../../versions.lock.json) | Deterministic lock generation must read confirmed publication output and reject mismatches |
| Security scanning and secret detection remain part of verification | [.github/workflows/analysis.yml](../../.github/workflows/analysis.yml) | Scope reduction may not silently omit secret/CodeQL analysis for applicable changes |
| Reduce duplicate workflow runs and operator transcription without changing product behavior | Release 1.12.0 observation, owner request 2026-12-16 | Target fewer runs per release lifecycle and one deterministic lock-pin step |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the current fan-out and merge-commit reruns | No migration work; conservative | 29 runs for a two-PR release; duplicates identical trees; noisy signal; repeated manual lock transcription | Not recommended |
| Remove checks or rely only on tag verification | Fewest runs | Late failure discovery; removes pre-merge barriers; weakens ADR-0075 guarantees; unacceptable | Rejected |
| Skip all workflows on `main` and rely on PR checks without tree proof | Simple | Cannot prove the merged/tagged tree equals what was checked; merge race on changing base | Rejected |
| Verify each candidate tree once, aggregate required checks, scope contract-only changes, and generate the lock PR deterministically | Targeted reduction in duplicated runs while preserving full verification for the exact tree; fail-closed | Requires a path classifier, trusted tree-identity check, branch-protection/merge-queue configuration and new tests | **Selected** (owner-accepted 2026-12-16) |
| Auto-publish images on tag and auto-merge the lock PR | Removes manual steps and PRs | Violates explicit owner-directed publication and review boundaries; bypasses branch protection | Rejected |
| Consolidate every component into one monolithic job | One run per event | Loses parallelism, failure isolation and component ownership; slower feedback | Rejected |

## 4. Decision

The project owner accepted this decision on 2026-12-16. The following is
binding for the release verification architecture:

1. **Expose one aggregate required verification gate per candidate event.**
   Existing component and root workflows MAY become reusable workflows or
   conditional jobs invoked by a single required caller workflow (the
   `analysis` security workflow MAY remain a separate required workflow). The
   aggregate result succeeds only when every required check selected for the
   changed scope succeeds; internal parallelism and detailed job logs remain.
2. **Classify changes fail-closed.** Add a repository-owned path classifier that
   maps a change set to the required checks:
   - changes to component source, build configuration, lockfiles, tests or
     contract validators require the full affected component gate;
   - mechanical contract re-vendor changes require contract verification for
     every affected consumer (authoritative artifact byte-identical, generated
     outputs current, typecheck/compile and contract tests) without requiring
     unrelated E2E, database, fuzz or soak suites;
   - lock-only changes require the release/lock/version verification gate;
   - unknown, unmatched or classification-error paths require the full matrix.
   Security/secret analysis remains required for every change it currently
   covers.
3. **Verify each candidate tree once.** Pull-request checks run against GitHub’s
   merge-result tree and record its exact tree SHA. A required `main` tree
   verifier may accept that verification without rerunning the full matrix only
   when GitHub confirms, for that exact tree/commit, successful check runs
   produced by trusted workflow definitions from the default branch. If the
   tree differs, the evidence is missing, or any required check is not successful,
   the verifier MUST fail closed and the full applicable matrix must run. A
   branch-authored artifact or summary alone is never trust evidence.
4. **Amend ADR-0075’s verification semantics.** This record amends
   ADR-0075-C05/C06 so that “complete check verification” means every required
   verification suite for the release tree has passed on that exact tree (through
   verified-tree reuse or a full `main` run), plus the required tag verification
   and any owner-directed publication run. Every workflow run that does execute
   must still conclude `success`; a deliberate verified-tree no-op is permitted
   only as defined above. ADR-0075-C01–C04 (approval provenance) and C07–C08
   (skipped-required-step failure and no suppression) remain unchanged.
5. **Generate lock-digest updates deterministically.** After an owner-directed
   image publication completes, a deterministic tool or workflow reads the
   registry-confirmed multi-arch index digests from the publication output,
   updates only the expected `versions.lock.json` fields, and opens a lock-update
   PR for normal review. It MUST NOT push to `main`, auto-merge or auto-publish
   images. The lock PR runs only the scope-required release/lock gate under the
   classifier unless other files changed.
6. **Preserve full release verification.** The tag-triggered `release-verify` run
   remains required and verifies the tag commit/tree against the released source
   and metadata; `publish-images` remains a separate owner-directed action.

Out of scope: versioning increments, approval evidence layout and authority,
image tag/digest semantics, runtime behavior, API contracts, database/storage,
qualification status and production deployment procedure.

## 5. Rationale

The baseline for 1.12.0 proves that the current process re-executes identical
content: 10 of 29 runs were reruns of merge trees identical to PR head trees.
Combining verified-tree reuse, an aggregate gate, fail-closed change scoping and
deterministic lock generation addresses the observed causes without removing
verification:

- Full component gates still run whenever component behavior could change.
- Contract-only changes still prove the authoritative artifact, generated
  bindings and consumer compilation/contracts; only unrelated heavy suites are
  omitted.
- The exact tree that lands on `main` is proved identical to a trusted green
  candidate; if proof fails, full verification runs.
- Lock pins are derived mechanically from the registry output instead of manual
  transcription.
- Owner approval, tag verification, image publication authorization and
  fail-closed behavior remain intact.

Trade-off: more repository tooling and a trust decision about GitHub check-run
evidence, plus initial configuration of workflow sources/merge queue or branch
protection. That complexity is bounded and testable; the alternative is repeated
duplicate runs on every release.

## 6. Binding architectural constraints and invariants

The following constraints are binding for implementation and release tooling.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0092-C01 | The candidate verification architecture MUST expose one required aggregate verification gate per PR/merge-group event, whose success requires every selected required check to succeed; component work may run as reusable/conditional jobs, and security analysis MAY remain a separate required workflow. | V01, V02 |
| ADR-0092-C02 | The repository MUST classify changes via a deterministic, fail-closed path classifier. Component source, build config, lockfile, test or contract-validator changes MUST run the full affected component gate; mechanical contract re-vendor changes MUST run contract verification for each affected consumer (artifact/vendor identity, generation freshness, typecheck/compile and contract tests); lock-only changes MUST run the release/lock gate; unknown or unmatched paths MUST run the full matrix. | V01, V02 |
| ADR-0092-C03 | Verification reuse MUST be bound to the exact Git tree SHA. A `main` verifier MUST confirm through GitHub’s trusted check-run data that required checks on the identical tree/commit were produced by trusted default-branch workflow definitions and concluded successfully; differing trees, missing evidence or any non-success MUST trigger the full applicable matrix. Branch-authored claims MUST NOT be trusted as proof. | V03, V05 |
| ADR-0092-C04 | ADR-0075-C05/C06 are amended as described in section 4: complete verification is exact-tree verification of every required suite plus tag verification and owner-directed publication; every executed workflow run must still succeed, and no required check may be skipped as a pass. ADR-0075-C01–C04 and C07–C08 remain binding unchanged. | V04, V05 |
| ADR-0092-C05 | After owner-directed image publication, a deterministic tool or workflow MUST derive `versions.lock.json` image pins only from registry-confirmed multi-arch index digests, update only expected fields and open a normal lock-update PR. It MUST reject missing, unreadable, mismatched or unexpected digest/version data and MUST NOT push directly to `main`, auto-merge or auto-publish. | V04 |
| ADR-0092-C06 | No required check may be removed, weakened, allowlisted or auto-rerun to obtain green; a red/failed/cancelled/timed-out/pending required run blocks release, and a failing test must be fixed at cause in a new commit. | V02, V05 |

## 7. Consequences and trade-offs

### Positive consequences

- Duplicate verification of identical merge trees is eliminated or reduced to a
  lightweight trusted identity check.
- Workflow-run noise drops substantially; failure signal is easier to read.
- Contract-only and lock-only changes stop triggering unrelated heavy suites.
- Lock digest transcription becomes deterministic and auditable.
- The verification standard remains exact-tree, fail-closed and owner-controlled.

### Negative consequences and risks

- The path classifier requires maintenance whenever a component adds build or
  contract paths; fail-closed defaults and tests mitigate stale mappings.
- Trusted tree-identity verification depends on GitHub check-run data and
  workflow-source configuration; misconfiguration could either block releases
  (safe) or falsely accept a tree if trust rules are wrong. Verification must
  therefore cover missing/forged evidence and branch-authored artifacts.
- Repository/branch-protection or merge-queue settings may require owner action.
- A real or flaky failure still requires a new commit and rerun; this decision
  does not hide failures.

### Compatibility and product behavior

No runtime, API contract, data, client or deployment behavior changes. Only CI
workflow topology, release tooling and the ADR-0075 verification interpretation
change. Existing release approval records and published artifacts remain valid.

## 8. Security, privacy and data integrity

- No new secrets or credentials are introduced. Workflows retain least-privilege
  token permissions; tree verification uses read-only GitHub API data.
- Trust in verification reuse must come from check runs generated by trusted
  default-branch workflow definitions bound to the exact tree/commit, not from
  mutable PR-controlled artifacts or commit-message claims.
- Security analysis (gitleaks/CodeQL) remains required where applicable; path
  scoping may not silence security findings.
- The lock generator MUST verify repository/version/digest shape against the
  registry publication output and reject mismatches; it has no authority to
  publish images or bypass PR review.
- Branch protection remains enforced; no direct `main` writes or protection
  bypasses are introduced.

## 9. Performance, memory and operational implications

Observed baseline (release 1.12.0): 29 workflow runs for 2 release PRs plus
publication. Illustrative target under this decision, assuming one aggregate gate
per PR head, trusted tree reuse on `main`, one tag verification and one lock PR:

- PR #78: initial gate 1 + follow-up gate 1 (only because of a real test failure)
  + `main` tree verifier 1 + tag `release-verify` 1 = 4;
- PR #79: lock PR gate 1 + `main` tree verifier 1 = 2;
- `publish-images`: 1;
- total **7 runs** (6 without the test-failure follow-up), versus 29.

Exact counts depend on whether components are consolidated into reusable jobs
and whether security analysis is included in the aggregate gate; the invariant
is that total runs must not grow and duplicate full verification of an identical
tree must disappear. Per-component job compute remains comparable for source
changes and decreases for contract-only/lock-only changes. The gate summary must
record the changed-path classification and tested tree SHA for observability.

## 10. Implementation, migration and recovery

Accepted sequencing:

1. Acceptance recorded in this ADR and the ADR index on 2026-12-16; the required
   reciprocal `amends`/`amended_by` relationship is recorded in ADR-0075 with the
   owner authorization entry in `design/evidence/adr-governance/authorizations.json`.
2. Add and test the fail-closed path classifier, aggregate verification workflow,
   trusted tree identity verifier and workflow-source/check-run configuration;
   update branch protection or merge settings with owner action where required.
3. Add the deterministic lock-pin generator and lock-PR workflow/tooling with
   digest validation tests.
4. Update `design/RELEASE.md`, `docs/supply-chain.md`/release documentation and
   the `melodee-release` skill guidance for the new verification steps.
5. Run a dry-run on the next release, record actual run count and full coverage
   evidence, and only then treat the new path as the normal release process.

Rollback: revert the CI/release-tooling change and return to the full matrix on
every commit; no data migration or stored-state change is involved. If trusted
tree verification is unavailable or fails, the system MUST fail closed to the
full matrix.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0092-C01, C02 | Unit tests for the path classifier covering source, build/lockfile, test, contract-validator, mechanical re-vendor, lock-only, documentation and unknown paths | Each path group maps to the required full or scoped checks; unknown paths select the full matrix; snapshots cover every repository component | Passed locally — tests/test_ci_scope.py |
| V02 | ADR-0092-C01, C02, C06 | Workflow/event fixture tests or a dry-run simulation of PR, synchronize, merge-tree identity, failed/cancelled/pending and skipped-job cases | Aggregate gate fails on any non-success; scoped contract/lock gates run required checks; full matrix runs when required; no required job may be skipped as pass | Passed locally — tests/test_ci_scope.py, tests/test_ci_hardening.py, tests/test_verify_verified_tree.py |
| V03 | ADR-0092-C03 | Integration test against GitHub API fixtures for identical tree, different tree, missing check evidence, non-trusted workflow source and branch-authored artifact claims | Only identical tree with trusted successful check runs reuses verification; all other cases fail closed and select full matrix | Passed locally with GitHub API fixtures — tests/test_verify_verified_tree.py |
| V04 | ADR-0092-C04, C05 | Tests for lock generator from publication output fixtures (valid, missing, mismatched, malformed, unexpected fields) and check that the resulting PR touches only `versions.lock.json` and passes the release/lock gate | Valid digests produce a reviewable lock-only diff; invalid input fails closed; no direct `main` or auto-merge path exists | Passed locally — tests/test_release_lock.py |
| V05 | ADR-0092-C03, C04, C06 | Release dry-run comparing run set and tested tree before/after, plus enumeration that every required verification for the released tree is green | No duplicate full-tree verification; exact release tree proven; all required checks green; run count measured and reported | Planned |

The implementation and local verification suites passed on 2026-12-16; V05
remains pending until a GitHub-hosted release lifecycle exercises the new
workflow topology and reports the measured run set. The 29-run baseline is
measured; target counts are planning estimates until V05.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0075](0075-release-approval-evidence-and-complete-check-verification.md) | Amends C05/C06 to define complete verification by exact-tree required verification with trusted reuse; approval evidence (C01–C04), skipped-required-step failure (C07) and no suppression (C08) remain unchanged. The required reciprocal `amended_by` link is recorded in ADR-0075 and the change is covered by the owner authorization in `design/evidence/adr-governance/authorizations.json`; ADR-0075 decision prose is unchanged. |
| Related | [ADR-0006](0006-flat-adr-directory-governance.md) | Governance and evidence discipline; this change follows the ADR workflow and requires owner acceptance |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Release versioning policy remains unchanged |
| Related | [ADR-0037](0037-release-versioning.md) | Component CalVer release versioning remains unchanged |
| Related | [ADR-0045](0045-product-version-tracks-api.md) | Product version tracking remains unchanged |
| Requirement | [AGENTS.md](../../AGENTS.md) | Owner-only architecture authority, no suppression, review and reporting requirements |
| Evidence | `git rev-parse 7aa1922^{tree} == 8779810^{tree}` and `41c2e3b^{tree} == 388b8b0^{tree}` | Observed 1.12.0 duplicate verification of identical trees |
| Evidence | GitHub Actions run list for 2026-12-16 (29 runs) | Baseline run count and failure/fan-out observations |
| Requirement | [design/RELEASE.md](../RELEASE.md) | Current release, image publication and lock-update procedure |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-16 | Proposed | Agent-authored proposal on owner request | Owner reviewed the 1.12.0 29-run release lifecycle and asked to turn the analysis into a concrete proposal/ADR: "yes do that". |
| 2026-12-16 | Accepted | Project owner | Owner instruction in the 2026-12-16 session after reviewing Proposed ADR-0092: "accepted". This authorizes the aggregate gate, fail-closed change scoping, verified-tree reuse, ADR-0075-C05/C06 amendment and deterministic lock-PR flow; workflow/branch-protection implementation and verification remain separate. |

Deterministic lock PR, verified-tree reuse, change scoping and GitHub
branch-protection/merge configuration implementation remain pending and must
follow the accepted constraints and verification plan.

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. This is a new decision accepted by the project
owner on 2026-12-16 based on the observed 1.12.0 release lifecycle and the
existing workflow configuration.

Implementation choices still to settle before landing:

- whether to enable GitHub merge queue/merge-group verification or rely on
  trusted pull-request merge-tree check runs plus a `main` identity verifier;
- the exact allowlist of mechanical contract-only paths and required consumer
  checks;
- whether the deterministic lock generator is operator-invoked after the
  owner-directed publication or triggered from the publication workflow;
- owner action for any GitHub branch-protection or workflow-source settings
  required by the trusted tree-verification design.
