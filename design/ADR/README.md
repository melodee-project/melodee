# Melodee architectural decision records (ADRs)

This directory is the **single, authoritative, flat repository of architectural decision records for Melodee**. It applies to the entire monorepo, including the API, CLI, Admin UI, Auth UI, distribution, deployment, storage, security, shared infrastructure and any future components.

This README defines the ADR governance policy. The root `AGENTS.md` MUST require compliance with this policy; every component-level `AGENTS.md` MUST inherit it without weakening it or introducing a competing ADR policy. See the [mandatory ADR template](0000-template.md).

The terms MUST, MUST NOT, SHOULD and MAY indicate mandatory requirements, prohibitions, recommendations and permitted choices, respectively.

## 1. Canonical layout (mandatory)

All ADRs MUST be Markdown files directly inside `design/ADR/`, relative to the repository root. The directory name is case-sensitive: uppercase `ADR` is required.

```text
melodee/
├── AGENTS.md
└── design/
    └── ADR/
        ├── README.md
        ├── 0000-template.md
        ├── 0001-distribution.md
        ├── 0002-origin-and-storage.md
        ├── 0003-single-repository-consolidation.md
        ├── 0004-automatic-ingest.md
        └── ... additional globally numbered ADR files
```

- Every ADR, including a Proposed, Accepted, Rejected or Superseded ADR, MUST be a direct child of `design/ADR/`.
- Subdirectories of `design/ADR/` are prohibited, including `api/`, `cli/`, `admin-ui/`, `auth-ui/`, `platform/`, `archive/` and any other directory.
- Component-specific or alternative ADR directories anywhere in the repository are prohibited. Lowercase `design/adr/` is not an alternative spelling.
- Do not create symlinks, duplicate authoritative records, per-component ADR indices or independent numbering sequences to circumvent this policy.
- `README.md` is the policy and complete index. `0000-template.md` is the mandatory template, not an architectural decision. Identifier `0000` is reserved permanently.
- Scope, affected components, categories and relationships belong in ADR metadata, not in filesystem paths.
- Component specifications, PRDs, plans, technical design documents and evidence MAY remain in their appropriate `design/` directories. They MUST link to canonical ADRs rather than establish competing architectural decisions. User-facing documentation belongs under `docs/`.
- Existing historical evidence and test fixtures containing ADR snapshots MUST NOT be treated as active decision records. Preserve necessary evidence without creating another authoritative ADR directory; any necessary noncanonical fixture representation must be explicitly identified and narrowly allowlisted by validation.

| Repository-relative path | Result |
|---|---|
| `design/ADR/0005-example-decision.md` | Valid location (illustrative filename) |
| `design/ADR/0000-template.md` | Valid reserved template |
| `design/ADR/api/0005-example-decision.md` | Prohibited: nested directory |
| `design/adr/0005-example-decision.md` | Prohibited: incorrect casing |
| `api/design/ADR/0005-example-decision.md` | Prohibited: noncanonical location |
| `design/ADR/archive/0005-example-decision.md` | Prohibited: historical ADRs also belong in the flat directory |

## 2. Architectural authority and product requirements

Accepted ADRs are binding architectural decisions for every developer and coding agent, regardless of the AI model, coding harness or component being modified. They describe decisions, rationale, constraints and consequences, not merely the current implementation.

- Explicit project-owner decisions and expressly delegated decisions establish authority. An authorized change of direction MUST be recorded in an ADR before implementing the changed architecture.
- Accepted ADRs, approved product requirements, feature-parity requirements, specifications and API contracts MUST all be satisfied. No agent may silently resolve a conflict between them by ignoring or rewriting one of them.
- A Proposed ADR is not authorization to change product behavior or architecture. An implementation, passing test, existing code path or agent recommendation is not evidence of owner acceptance.
- A component-scoped ADR MAY refine a broader decision only within the constraints of that decision. Scope does not give a record authority to override another record; conflicting changes require explicit approval and supersession of the affected decision(s).
- More recent dates, higher ADR numbers and proximity to a component do not automatically override an Accepted ADR.
- If approved requirements and Accepted ADRs conflict, or the relevant decision is missing or ambiguous, stop the affected implementation, record the conflict and request the necessary decision. Unrelated work may proceed.
- ADRs do not replace requirements or feature-parity inventories. Do not remove, weaken or defer an established capability merely because it is absent from the ADR index.

## 3. Mandatory ADR creation triggers

Create a new ADR when a change introduces, selects, changes or supersedes a consequential architectural decision, including any of the following:

| Area | ADR required when a decision changes or establishes… |
|---|---|
| Architecture | Component boundaries, responsibilities, integration patterns, ownership or dependency direction |
| Product behavior | Established capabilities, compatibility guarantees, unattended operations or other lasting product semantics |
| Data and storage | Canonical identity, data ownership, persistence engines, schema strategy, migration policy, consistency, durability, retention or deletion semantics |
| APIs and clients | Material contract, protocol, compatibility, API versioning or cross-component behavior |
| Security and privacy | Authentication, authorization, trust boundaries, privilege, credential handling, exposure or privacy posture |
| Background processing | Ingestion, scheduling, concurrency, retries, cancellation, failure recovery or job lifecycle strategy |
| Performance and reliability | Architectural resource limits, memory management, availability, scalability or performance strategy |
| Deployment and operations | Service topology, distribution, infrastructure, storage mounts, upgrade, backup or recovery strategy |
| Dependencies and tooling | Significant frameworks, runtimes, databases, external services or architectural dependencies that create lasting constraints |
| UI architecture | Application structure, state ownership, accessibility architecture or a binding cross-screen/component convention |
| Governance | ADR policy, engineering quality gates, release policy or other consequential project-wide rules |
| Decision history | An amendment, reversal, replacement, exception or change of direction affecting an Accepted ADR |

An ADR is normally **not** required for a routine bug fix that restores approved behavior, an implementation of an already Accepted ADR, a localized refactor within existing architectural constraints, ordinary test additions, documentation corrections, minor UI presentation changes or routine dependency updates that introduce no consequential new decision. If such work actually changes an architectural constraint, one of the mandatory triggers applies regardless of the task label.

A code change touching architectural areas is a reason to assess impact, not automatic proof that a new ADR is needed. Do not create low-value ADRs merely to satisfy a metric or a file-path rule. Use an existing ADR when it already governs the decision.

## 4. Mandatory coding-agent workflow

### Before implementation

1. Read root `AGENTS.md`, relevant component instructions, this README and the complete ADR index.
2. Identify affected components and relevant requirements, contracts and ADRs. Read the full applicable records, including Accepted supersession and refinement relationships, not just index summaries.
3. During consolidation, also inspect any still-applicable decision references in `api/design/DECISIONS.md` if that file remains present. Report conflicts or unmigrated architectural decisions; do not treat its contents as an alternative source of authority.
4. Record a brief architectural impact assessment in the task plan or equivalent reviewable work record:
   - Affected components and architectural boundaries.
   - Applicable ADR IDs and requirements reviewed.
   - New or changed architectural decision: `none`, `new`, `superseding`, or `uncertain`.
   - Whether a new ADR is required and the reason.
   - Conflicts, unresolved decisions and approval status.
   - Planned architectural or behavioral verification.
5. If an ADR is required, create it using `0000-template.md`, assign a global ID and update the index. Present the decision, credible alternatives and trade-offs before implementing the changed architecture.
6. Proceed with the architectural change only when the decision is Accepted by the owner or an expressly delegated authority. An explicit owner instruction selecting the architectural direction is sufficient approval for that precise decision; record its provenance without asking the owner to repeat it. A general instruction to implement, fix everything or work unattended does not by itself delegate architectural authority.

While approval is pending, analysis, documentation and non-production exploration that cannot introduce the unapproved design into the product MAY proceed. Do not merge or land production implementation of a Proposed decision. Continue independent, non-conflicting tasks where possible.

### During implementation

- Follow the constraints and verification requirements in the applicable Accepted ADRs.
- If a new architectural decision becomes necessary, repeat the assessment and decision process before implementing that part of the work.
- Do not change tests, contracts, requirements or ADRs merely to make a nonconforming implementation pass.
- Preserve existing capabilities unless an authorized decision and applicable requirement updates explicitly change them.
- If implementation evidence contradicts an ADR, report the discrepancy. Fix nonconforming code or obtain authorization for a new decision; do not silently change the ADR to match the code.

### Before completing or submitting work

- Reassess the actual diff, including changes discovered after the initial plan.
- Record the final impact assessment in the completion report and PR description or equivalent reviewable change record.
- Identify ADRs reviewed, created or superseded, approval provenance, architectural tests run and any unresolved deviations.
- Update the ADR index, references, requirements and relevant documentation in the same change as the associated decision or implementation.
- Do not report architectural compliance as verified when tests, review or approval remain incomplete. Report the affected work as partial or blocked, with the precise reason.
- An independent reviewer of consequential changes MUST check actual code and evidence, not merely trust the implementing agent's assessment.

## 5. Identifiers, filenames and index

- Use `NNNN-short-kebab-case-title.md` with a four-digit, zero-padded global identifier (for example, `0042-automatic-ingest.md`). The matching document title is `# ADR 0042 — Automatic inbound ingestion`; its metadata ID is `ADR-0042`.
- Reserve `0000` for the template. Real ADR IDs begin at `0001`.
- Use the next integer after the highest globally allocated ID, considering the index, existing records and historical ID reservations. Do not fill old gaps, restart numbering for a component or reuse an ID after rejection or supersession. If the range is exhausted, obtain an explicit numbering policy change rather than silently rolling over.
- Before assigning a number and before merging, check the latest available target-branch inventory and concurrent changes. A collision MUST be resolved before merge, with references updated. An unpublished conflicting draft may be reassigned; never silently change an established ADR identity.
- ADRs retain their identity and filename after acceptance, rejection or supersession. Approved exceptional migrations MUST preserve the old-to-new mapping and update all affected references, indices and the root changelog as appropriate.
- Use canonical globally unique identifiers and relative links to files. Historical component-qualified IDs are aliases for migration/reference purposes only, not a parallel numbering system.
- Maintain one complete index in this README, ordered numerically, containing every real ADR exactly once, regardless of status. The template is excluded. Each entry includes ID, title, status, affected components or scope and a short description or qualification.
- Prefer deterministic generation/checking of the index from ADR metadata after migration. A new or changed ADR and its matching index update MUST be part of the same change. Do not edit a generated index independently of the source records.

## 6. ADR lifecycle and authorization

Use exactly these case-sensitive `status` values in YAML front matter:

| Status | Meaning and authority |
|---|---|
| `Proposed` | A decision awaits approval. Coding agents MAY author proposals. State the pending decision or evidence; this is not binding architectural authority. |
| `Accepted` | Explicitly authorized decision. Requires recorded approving authority, approval date and traceable approval reference. Binding unless superseded. |
| `Rejected` | The authorized decision-maker declined the proposal. Record the rejection date, authority, reference and reason. Retain the record. |
| `Superseded` | An Accepted ADR has been replaced by one or more explicitly Accepted successor ADRs. Record the supersession date, authority, reference and successor links. Retain the record. |

Allowed lifecycle transitions are `Proposed → Accepted`, `Proposed → Rejected` and `Accepted → Superseded`. An ADR may be created directly as Accepted when explicit approval already exists and is recorded. Do not reopen a Rejected or Superseded record; create a new proposal that references it instead.

- Only the project owner or an expressly delegated authority acting within the delegated scope may accept, reject or authorize supersession. Agents MUST NOT grant themselves this authority or infer it from an implementation request.
- Status qualifiers, independent review, implementation progress and production qualification are separate metadata or evidence. They never replace a canonical lifecycle state. Acceptance does not prove implementation or production readiness.
- An Accepted record's substantive decision, rationale and constraints are historical, not mutable design notes. Change them through a new ADR. For an amendment, preserve the previous record and explicitly identify the replaced provisions; if the whole prior decision is replaced, mark it Superseded and link the Accepted successor. For partial amendments, the prior record remains Accepted for unaffected provisions and must link to its Accepted amendment. Resolve contradictions explicitly.
- Correct typographical errors, broken links and factual metadata only with transparent change history. Do not disguise substantive edits as corrections. Index, relationship, status and verification-evidence updates may be made when justified and authorized as applicable.
- A successor MUST identify what it replaces and why. When the successor or amendment becomes Accepted, the prior record MUST link back to it; validate reciprocal links for these Accepted relationships and prevent cycles in replacement/refinement chains. Do not supersede a record while its proposed replacement is unaccepted.
- Pending proposals remain Proposed until explicitly resolved. Age alone is not acceptance, rejection or permission to delete them. Surface old unresolved proposals during review.

## 7. Mandatory record format

Copy [0000-template.md](0000-template.md) for every new ADR. YAML front matter is the canonical machine-readable metadata; the Markdown body explains the decision. Do not introduce a separate handwritten status line that can disagree with the metadata.

Required metadata fields and their meaning are defined by the template:

- Identity: `id`, `title`, `status`, `record_kind`, `scope`, `components`, `categories`, `summary`.
- Dates and authority: `date_recorded`, `date_proposed`, `date_accepted`, `date_rejected`, `date_superseded`, `decision_authority`, `decision_reference`, `status_authority`, `status_reference`.
- Relationships: `supersedes`, `superseded_by`, `amends`, `amended_by`, `refines`, `related_adrs`, `legacy_ids`.
- Qualification: `qualification`, separate from decision status.

Use ISO dates (`YYYY-MM-DD`), `null` for not applicable or genuinely unknown values and `[]` for empty lists. Use explicit component identifiers (for example, `api`, `cli`, `admin-ui`, `auth-ui`, `distribution`, `infrastructure`, `repository`) and descriptive lower-case categories. Scope is `platform`, `cross-component` or `component`. Components identifies the affected areas even for platform decisions; component-scoped records identify exactly one owning/affected component. Use actual repository vocabulary and keep it consistent. Related ADR arrays contain canonical IDs; the body provides human-navigable links where applicable.

`record_kind` is `decision` or `as-built`. All new Proposed records require a real recorded/proposed date. For Accepted records, acceptance provenance and date are mandatory; do not fabricate missing legacy approval evidence. Legacy records lacking verified metadata require explicitly tracked migration exceptions, not guessed values, and are not thereby reapproved or automatically demoted. Dates for proposal, acceptance and recording are distinct; a documented pre-consolidation decision may have been recorded later.

All body sections in the template MUST be present. Mark a genuinely inapplicable section `Not applicable — <reason>` instead of omitting it. The decision, rationale, constraints, authority and verification sections must contain substantive information appropriate to the status. For a proposal, distinguish recommendations from decisions. Do not leave template placeholders in real ADRs.

## 8. As-built records and amend-on-contact

When a load-bearing architectural area lacks a recorded decision, document the architecture discovered during work in the same change (amend-on-contact). Do not mistake existing implementation for approved direction.

- Use `record_kind: as-built` and identify the record as an as-built reconstruction in its body.
- Cite the code, commits, tests, configuration, previous records or other evidence relied upon. Distinguish observed behavior from inferred rationale, and label unknowns explicitly.
- Keep a new reconstructed ADR Proposed until the project owner or authorized delegate confirms the description and decision. Existing status history must not be silently rewritten during migration.
- Do not claim reconstructed rationale is historical owner intent. Do not infer approval from a passing test or from code existing on `main`.
- Where observed behavior conflicts with approved requirements or Accepted ADRs, report it as a discrepancy, not a replacement decision.

The previous index identifies two as-built records to preserve and reconcile during migration: legacy API ADR 0012 (ingestion pipeline, `0012-ingestion-pipeline-as-built.md`) and legacy API ADR 0013 (MQL engine, `0013-mql-engine-as-built.md`). Their final global identifiers must come from the actual migration inventory.

## 9. Architectural verification and automated enforcement

ADR compliance is a required repository quality gate, not an optional documentation convention. Implement and maintain deterministic local validation and mandatory CI validation through the existing repository quality-gate mechanism. This policy specifies the required checks; it does not itself implement the validator or configure branch protection.

| Rule | Required enforcement |
|---|---|
| Canonical location and case | Fail if the active ADR layout differs from `design/ADR/`, including case-only variants or component ADR directories. Check tracked paths, and local workspace paths where supported. |
| Flat layout | Fail for any subdirectory or symlink inside `design/ADR/`, including untracked directories during local validation. |
| Identifiers | Fail for duplicate IDs, malformed filenames, ID/title mismatches, reused retired IDs or invalid use of `0000`. Check new allocations against the target baseline. |
| Schema and sections | Fail for missing/invalid required fields, invalid statuses, inconsistent dates, unresolved placeholders, missing sections or invalid scope. |
| Approval and lifecycle | Fail for missing required approval evidence, invalid transitions or unauthorized changes where verifiable. Check changes against the target baseline, not only the working tree. |
| Historical integrity | Fail or require explicit authorized review for substantive changes, deletions or renames of established decision records. Do not permit an agent to self-approve exceptions. |
| Relationships | Fail for unresolved canonical links, invalid relationship IDs, contradictory or missing reciprocal links for Accepted amendments/supersessions, illegal supersession and cyclic replacement/refinement chains. |
| Index | Fail for missing, duplicate, stale or broken entries and incorrect metadata after migration. |
| Architectural impact assessment | Require a completed, reviewable assessment for code/configuration changes; require cited ADR or a reasoned no-new-ADR declaration. No new ADR is required merely to pass the gate. |
| Architectural hotspots | Require additional review or an explicit assessment for changes to sensitive boundaries (e.g., auth, persistence, scheduling, storage or contract code). Do not claim a path heuristic can establish semantic compliance. |
| Architectural fitness | Run applicable automated tests that enforce Accepted decision constraints; fail on violated testable invariants. |
| Governance integrity | Apply equivalent review to changes in policy, validator, gate configuration and allowlists. Prohibit bypasses or silent weakening. |

New validators MUST include positive and negative tests, including nested folders, incorrect casing, duplicate IDs, invalid status, missing approval, broken references, stale index, forbidden status transition and substantive changes to Accepted records. Integrate with the existing quality gate rather than creating an optional parallel pipeline. Keep validation dependency-light and deterministic; reuse supported project tooling where practical.

Automated checks can establish structure, consistency and testable properties, not whether a natural-language decision is semantically correct or a claimed approval is genuine. Use the available trusted owner/reviewer approval mechanism and independent review for these matters. If those controls are unavailable, report the limitation and do not claim full enforcement. Required checks and protection settings must prevent unauthorized bypass where repository configuration supports them.

For each Accepted ADR, identify specific verification evidence: tests, database constraints, contract checks, dependency checks, operational probes or reproducible review procedures. Prefer executable architectural fitness tests wherever feasible. Examples include unattended inbound ingestion, canonical track identity, authentication boundaries and storage mount-loss recovery. An assertion that the code compiles is not sufficient verification of an architectural guarantee.

## 10. ADR index

The following four entries are preserved from the supplied pre-migration index. **This index is incomplete until all existing component records have been inventoried, migrated and reconciled.** Do not use this initial inventory as proof that there are no other decisions. Do not remove this warning until the actual repository inventory, links, metadata, historical aliases and decision references have been verified. Populate this same table with every migrated record, not additional component tables.

<!-- ADR-INDEX:BEGIN -->
| ADR | Subject | Status | Scope / qualification |
|---|---|---|---|
| [ADR-0001](0001-distribution.md) | Single official distribution (four separate repositories) | Superseded | Distribution; replaced by ADR-0003; historical record only |
| [ADR-0002](0002-origin-and-storage.md) | Candidate same-origin edge and storage layout | Proposed | Distribution; open; requires explicit owner decision; not current architecture guidance |
| [ADR-0003](0003-single-repository-consolidation.md) | Consolidate the four components into one repository | Accepted | Repository; accepted by the owner, 2026-12-01 |
| [ADR-0004](0004-automatic-ingest.md) | Automatic ingestion from reserved inbound drop directories | Accepted | Automatic ingestion; pre-consolidation decision dated 2026-08-10; record committed with the feature on 2026-12-03 |
<!-- ADR-INDEX:END -->

### Migration and reconciliation requirements (one-time)

The previous layout used `design/adr/` and component directories for API, CLI and Auth UI. These are legacy source locations, not permitted destinations. The following work is required before declaring the policy fully implemented:

1. Inventory actual ADR documents and indices in all former locations, including any component-specific `design/` trees; inspect `api/design/DECISIONS.md` and all references. Capture existing IDs, paths, content, status, dates, authority and relationships before moving records. Do not rely solely on this README's inventory.
2. Preserve the four existing root identifiers where possible. Assign globally unique IDs to migrated component records using deterministic ordering; keep a durable old-path/old-ID to new-ID crosswalk (in migration evidence and each migrated record's `legacy_ids` as applicable). Investigate every collision; do not assume which decision should be merged or discarded.
3. Normalize records to the template without inventing rationale, dates, approval references, scope or review results. Preserve original decision substance and historical status; record unknown metadata and any validation exceptions explicitly with an owner resolution path. Do not automatically approve unresolved proposals. Use the existing root dates as reported, not as independent proof of approval.
4. Update all active links, decision references, `AGENTS.md` files, documentation, tests, scripts and index entries. Record the migration and mappings in the root changelog or linked durable migration evidence. Handle case-only renames safely using version control and verify the final path casing.
5. Remove obsolete active indices and ADR directories after successful migration; preserve historical evidence/fixtures without treating them as authoritative records. Reconcile `api/design/DECISIONS.md` so it refers to the canonical records and cannot issue competing decisions.
6. Record the explicitly owner-directed flat-directory governance decision as a new ADR using its actual provenance, approval date and next available global ID. The README and template are policy artifacts, not substitutes for the decision record.
7. Implement and run the local and CI validation requirements, test both permitted and prohibited structures, and obtain independent review of the migration and policy compliance. Report remaining exceptions and blocked work. Only remove the incomplete-index warning when the index is actually complete; do not mark enforcement verified without evidence.

All future work MUST follow this policy. Migration exceptions must be limited to preserving historical records and evidence, explicitly enumerated and tracked; they do not authorize new noncanonical ADRs, invented history or unapproved architectural changes.
