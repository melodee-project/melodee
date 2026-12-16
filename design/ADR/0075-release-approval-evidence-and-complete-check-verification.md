---
id: ADR-0075
title: "Recorded owner approval and complete check verification for every release"
status: Accepted
record_kind: decision
scope: "platform"
components:
  - "distribution"
  - "repository"
categories:
  - "governance"
  - "release"
  - "quality-gate"
summary: "A release may proceed only from durable, human-recorded owner approval evidence, and no release is complete until every workflow run for the release commit has concluded successfully."
date_recorded: "2026-12-13"
date_proposed: "2026-12-13"
date_accepted: "2026-12-13"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-13 Release 1.8.0 session: 'We also need to adjust the ADR that when a human is using the make release skill that provided evidence of the approval' and 'ensure that the release skill includes validating that all related actions complete without error; there are several failing https://github.com/melodee-project/melodee/actions'."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-13 Release 1.8.0 session: 'We also need to adjust the ADR that when a human is using the make release skill that provided evidence of the approval' and 'ensure that the release skill includes validating that all related actions complete without error; there are several failing https://github.com/melodee-project/melodee/actions'."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0092
refines:
  - ADR-0016
  - ADR-0045
related_adrs:
  - ADR-0006
  - ADR-0016
  - ADR-0037
  - ADR-0045
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-13. Provenance records at design/evidence/releases/ are established for 1.8.0. Enforcement is procedural through the melodee-release skill plus the existing quality gates; a deterministic repository check for the approval record remains an open follow-up (see section 11)."
---

# ADR 0075 — Recorded owner approval and complete check verification for every release

## 1. Context and problem statement

Melodee publishes product releases from a single repository (ADR-0003) under a
governed versioning policy (ADR-0016, ADR-0037, ADR-0045). The release procedure
is executed by a human operator, frequently through an agent-driven skill
(`melodee-release`), and it performs consequential, hard-to-reverse actions:
version bumps, a merge to `main`, an annotated `v<SemVer>` tag, a GitHub release
and optionally container-image publication.

Two gaps were observed while preparing release 1.8.0:

1. **Approval was implicit.** The release skill treated "invoking the skill for a
   version" as the owner's authorization. That is an inference about a tool
   invocation, not durable evidence. Nothing in the repository recorded *who*
   approved *which* version, on *what* date, for *which* scope, or which actions
   were explicitly withheld. A later reader (or auditor) could not distinguish an
   owner-authorized release from an agent-initiated one.
2. **"Green" was under-specified.** The skill watched the pull-request checks.
   Release 1.8.0's PR was opened with seven failing checks spread across five
   workflows (distribution, api, admin-ui, auth-ui, website). Watching only the
   checks attached to the PR, and treating a partial local gate as sufficient,
   allowed a release candidate to be presented as ready. A release is not a
   source-only event: it is complete only when every workflow run associated with
   its commit, PR, tag and GitHub release has concluded without error.

Both gaps are governance problems, not code defects. Without a decision, a release
can be tagged with no auditable authorization and with silently failing
automation.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Only the project owner or an expressly delegated authority may authorize a release | [AGENTS.md](../../AGENTS.md), [README.md](README.md) §6 | An agent may record approval but never originate it |
| A root tag is a source baseline, not a publication or qualification | [AGENTS.md](../../AGENTS.md) | Approval scope must be explicit per action |
| Substantive changes require reviewable evidence, not agent self-approval | [README.md](README.md) §9, `design/evidence/adr-governance/authorizations.json` | Approval evidence is a durable repository artifact |
| Versioning and dating belong to the release process | [ADR-0016](0016-ecosystem-versioning.md), [ADR-0045](0045-product-version-tracks-api.md) | The approval record precedes any version mutation |
| A failed gate must fail the release; never suppress a failure to get green | [AGENTS.md](../../AGENTS.md) | Completion requires all runs successful |
| Hosted CI runs distinct per-component workflows | `.github/workflows/` | Verification must enumerate all runs for a commit, not one workflow |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the implicit "invoking the skill is authorization" convention | No new artifacts | No auditable evidence; indistinguishable from agent self-authorization; violates README §6 in spirit | Rejected |
| Record approval only in the release PR description or commit message | Low friction | Mutable by edit, not a standing record, lost when the branch is deleted, no consistent field set | Rejected as sole evidence |
| Record approval in a committed evidence file per release | Durable, reviewable, versioned with the tagged source, consistent shape | Adds one small file per release; requires the operator to capture the instruction faithfully | **Selected** |
| Track approval in an external system only | Purpose-built for approvals | Not in the tagged source; unavailable to offline readers and to CI; contradicts the repository-evidence principle | Rejected |
| Verify only the checks attached to the PR | Simple, one command | Missed five failing workflows in 1.8.0; excludes tag and release-triggered runs | Rejected |
| Enumerate every workflow run for the commit and require success | Catches all automation, including post-merge and release runs | Requires explicit enumeration instead of a single watch; run discovery has a short lag | **Selected** |

## 4. Decision

A release MUST be authorized by recorded, durable owner approval before any
release mutation, and it MUST NOT be reported complete until every associated
automation run has concluded successfully.

1. **Approval evidence.** Before Phase 2 of the release procedure (the first
   version mutation), a human-friendly, committed record MUST exist at
   `design/evidence/releases/<version>/approval.md`. It MUST state the approving
   authority, the approval date, the exact version and its ADR-0016 increment
   rationale, the durable authorization reference (a verbatim owner instruction,
   issue, PR comment or decision-log entry), the actions authorized (pull request,
   merge, tag, GitHub release, and separately image publication and deployment),
   and the actions explicitly withheld.
2. **Provenance, not origination.** An agent or automated tool MAY transcribe an
   approval that already exists. It MUST NOT create, infer or extend an approval.
   A general instruction to "cut a release", "fix everything" or "work
   unattended" authorizes the ordinary PR/merge/tag/release sequence for the named
   version and nothing more.
3. **Evidence ships with the release.** The approval record MUST be committed in
   the release work so that it is part of the tagged source. Deleting the work
   branch after merge MUST NOT delete the record.
4. **Complete check verification.** A release is "green" only when every workflow
   run whose head commit is the release commit — including pull-request runs, the
   default-branch runs created by the merge, the tag-triggered verification run
   and any owner-directed publication run — has concluded `success`. Failing,
   cancelled, timed-out and pending runs are all blocking. A required step that
   was skipped is a failure, not a pass.
5. **Enumeration is mandatory.** Verification MUST enumerate runs by commit
   (`gh run list --commit <sha>` or equivalent) and check each run's conclusion,
   rather than relying on the checks attached to the pull request or on a single
   workflow watch.
6. **No suppression.** A red run MUST be diagnosed and fixed at its cause.
   Allowlisting, skipping, disabling, weakening, force-pushing past protection or
   re-running until it happens to pass are prohibited.

Scope: the release procedure and its tooling, the evidence layout under
`design/evidence/releases/`, and the release skill's gates. It does not change
runtime behaviour, the API contract, storage, or the qualification status model.

## 5. Rationale

Committed evidence is the only artifact that is simultaneously durable, reviewable,
versioned with what it authorizes, and readable offline by a future maintainer or
CI job. It matches the repository's existing conventions for ADR authorizations
(`design/evidence/adr-governance/`) and owner decisions
(`design/evidence/adr-migration/OWNER-DECISION.md`), so a reviewer looks in one
kind of place for proof of authorization.

Enumerating runs by commit is the direct remedy for the observed failure mode: the
1.8.0 candidate had passing PR checks for some workflows while five other
workflows were red. Verifying a named workflow, or "the PR", is structurally
unable to catch automation that the PR view does not surface.

The trade-off accepted is small, deliberate friction at the start of a release
(capture the instruction) and slightly more verbose verification at the end
(enumerate runs). Both are far cheaper than an unauthorized tag or a release
announced while CI is failing.

The owner directed both elements directly on 2026-12-13; the analysis above
explains the selection but is not the origin of the decision.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0075-C01 | No release mutation (version bump, changelog dating, release PR, merge, tag or GitHub release) MUST occur before `design/evidence/releases/<version>/approval.md` exists in the working tree. | V01, V02 |
| ADR-0075-C02 | The approval record MUST name the approving authority, the approval date, the exact version, the ADR-0016 increment rationale, a durable authorization reference, the authorized actions and the withheld actions. | V01 |
| ADR-0075-C03 | An agent MUST NOT originate, infer or widen an approval; it MAY only transcribe one that already exists. | V02 |
| ADR-0075-C04 | The approval record MUST be committed and MUST remain present in the tagged source after the work branch is deleted. | V03 |
| ADR-0075-C05 | A release MUST NOT be declared complete while any workflow run for the release commit, its pull request, its tag or its GitHub release is failing, cancelled, timed-out or pending. | V04 |
| ADR-0075-C06 | Verification MUST enumerate all workflow runs by commit SHA and MUST check every run's conclusion individually. | V04 |
| ADR-0075-C07 | A skipped required step MUST be treated as a failure for release completion purposes. | V04 |
| ADR-0075-C08 | A red run MUST be fixed at its cause; allowlisting, skipping, disabling, weakening, protection bypass and retry-until-green are prohibited. | V02, V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Every released version has a durable, reviewable authorization record in the
  tagged source.
- An agent's action is distinguishable from an owner's decision.
- Release readiness is defined precisely, so a partially red release cannot be
  presented as complete.
- The record doubles as the release scope statement, reducing scope drift.

### Negative consequences and risks

- One extra committed file per release, and operator discipline in capturing the
  instruction faithfully.
- Run enumeration can be briefly incomplete immediately after a push; mitigation
  is to re-list until no new runs appear for the commit before concluding.
- The record can still be forged by a determined agent; verification is procedural
  today, and authenticity remains a human-review responsibility (section 11).

### Compatibility and product behavior

No runtime, contract or data compatibility impact. The change affects only the
release procedure and its tooling. Historically released versions are not
retroactively required to carry a record.

## 8. Security, privacy and data integrity

Approval records MUST NOT contain credentials, tokens, private keys, personal
data beyond a role or name the owner already publishes, or private
security-review material. They record authorization, not secrets. The record is
committed to a public repository, so it MUST be written for public reading.

This decision strengthens integrity: it prevents an agent from manufacturing
authority for a consequential, widely-visible action (tagging and announcing a
release).

## 9. Performance, memory and operational implications

Negligible. One small Markdown file per release and a bounded set of `gh run list`
queries. Enumeration cost grows with the number of workflows (currently eight),
which is bounded.

## 10. Implementation, migration and recovery

- **Evidence layout:** `design/evidence/releases/<version>/approval.md`, committed
  alongside the release preparation.
- **Skill:** `melodee-release` gains a Phase 0 approval-evidence gate and replaces
  pull-request-only check watching with commit-scoped run enumeration in its merge
  and artifact phases.
- **Recovery:** if approval evidence is missing for an in-flight release, stop,
  obtain the owner's approval, record it, and resume. If a tag was already pushed
  without evidence, record the approval retroactively with an explicit note that it
  was captured after the fact; do not fabricate a pre-release date.
- **First application:** release 1.8.0 records
  `design/evidence/releases/1.8.0/approval.md`.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0075-C01, C02 | Review the approval record against the required field set before the first release mutation | Every required field present and specific to the version | Passed for 1.8.0 — `design/evidence/releases/1.8.0/approval.md` |
| V02 | ADR-0075-C03, C08 | Review that the recorded reference is a real owner instruction and that no approval was authored by the executing agent; no gate suppression in the release diff | Reference is verbatim and pre-dates the release; no allowlist, skip or weakened check in the diff | Passed for 1.8.0 by owner-confirmed review in the release session |
| V03 | ADR-0075-C04 | Confirm the record exists in the tagged commit after merge and branch deletion | Record present in `git show v<version>:design/evidence/releases/<version>/approval.md` | Planned for the 1.8.0 tag |
| V04 | ADR-0075-C05, C06, C07 | Enumerate runs by commit and inspect every conclusion | Every run `success`; none failing, cancelled or pending | Planned for the 1.8.0 release close-out |

Remaining gap: V01 and V02 are currently procedural (human review via the skill),
not deterministic repository checks. A follow-up MAY add a checker that asserts
the presence and required fields of the approval record for the version in
`VERSION`; that is implementation work and does not change this decision.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Adds an authorization gate to the versioning procedure without changing increment semantics |
| Refines | [ADR-0045](0045-product-version-tracks-api.md) | Adds the approval requirement to the product-version-track record; the equality rule is unchanged |
| Related | [ADR-0037](0037-release-versioning.md) | CalVer component release versioning; approval evidence applies to product releases and optionally to component releases |
| Related | [ADR-0006](0006-flat-adr-directory-governance.md) | Supplies the evidence-and-review principle this record applies to releases |
| Requirement | [AGENTS.md](../../AGENTS.md) | Owner-only authorization; no agent self-approval; report literal results |
| Evidence | `design/evidence/releases/1.8.0/approval.md` | First applied approval record |
| Evidence | `design/evidence/adr-governance/authorizations.json` | Precedent for committed authorization evidence |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-13 | Proposed | Release session (agent-authored) | Drafted during the 1.8.0 release after observing seven failing checks across five workflows and the absence of durable approval evidence |
| 2026-12-13 | Accepted | Project owner | Owner instruction in the 2026-12-13 session: "We also need to adjust the ADR that when a human is using the make release skill that provided evidence of the approval" and "ensure that the release skill includes validating that all related actions complete without error; there are several failing https://github.com/melodee-project/melodee/actions" |

The owner selected the direction directly. The agent transcribed the instruction
and wrote the supporting analysis; it did not originate the decision.

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. This is a new governance decision recorded from a
direct owner instruction.

Outstanding follow-up: a deterministic repository check for the approval record's
presence and required fields (section 11). Until it exists, compliance is verified
by review through the release skill, and that limitation is reported rather than
claimed as automated enforcement.
