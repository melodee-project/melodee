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
- Existing historical evidence and test fixtures containing ADR snapshots MUST NOT be treated as active decision records. Preserve necessary evidence without creating another authoritative ADR directory; any necessary noncanonical fixture representation must be explicitly identified and narrowly allowlisted by validation. The local validator excludes the gitignored `dev/qualification/` snapshots and `auth-ui/tests/integration/.state/` test state through the ignored-directory scan and the explicit `HISTORICAL_FIXTURE_PREFIXES` allowlist in `scripts/adr.py`; these are evidence, not authoritative records.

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

The previous index identifies two as-built records to preserve and reconcile during migration: legacy API ADR 0012 (ingestion pipeline) and legacy API ADR 0013 (MQL engine). Their global identifiers are [ADR-0018](0018-ingestion-pipeline-as-built.md) and [ADR-0019](0019-mql-engine-as-built.md); both were accepted on 2026-12-05 as accurate as-built descriptions after verification of the cited evidence. Their legacy identifiers are preserved in `legacy_ids` and the migration crosswalk.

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

**Implemented enforcement.** [`scripts/adr.py`](../../scripts/adr.py) performs the deterministic checks in this section. The root gate [`scripts/do-prechecks.py`](../../scripts/do-prechecks.py) runs `python3 scripts/adr.py check`, and the distribution workflow additionally validates historical integrity with `--baseline-ref` against the target branch. [`tests/test_adr.py`](../../tests/test_adr.py) covers the required positive and negative cases, including the tracked legacy exceptions. `make adr-check` runs the check directly. A validator failure fails the gate; the validator's structure, schema, lifecycle, relationship, index and historical-integrity rules do not establish the semantic correctness of a decision or the authenticity of a claimed approval. The architectural impact assessment is required by the repository pull-request template; it is a human-review artifact, not a deterministic check, and this limitation is reported rather than claimed as automated enforcement.

Historical integrity compares both decision-bearing prose and the lifecycle, approval and relationship metadata against the target baseline. A substantive post-migration change to an established record is accepted only with a reviewed entry in [`design/evidence/adr-governance/authorizations.json`](../evidence/adr-governance/authorizations.json) that names the ADR, the exact baseline and current file SHA-256 values, the authorizing authority and a durable authorization reference. An agent MUST NOT add an authorization entry for its own change; an entry requires owner or expressly delegated authority review. The validator cannot verify that the claimed authorization is authentic, so the authorizing review must. Legacy approval exceptions are restricted to the fixed migration set in `scripts/adr.py`; they cannot be extended to new records.

Automated checks can establish structure, consistency and testable properties, not whether a natural-language decision is semantically correct or a claimed approval is genuine. Use the available trusted owner/reviewer approval mechanism and independent review for these matters. If those controls are unavailable, report the limitation and do not claim full enforcement. Required checks and protection settings must prevent unauthorized bypass where repository configuration supports them.

For each Accepted ADR, identify specific verification evidence: tests, database constraints, contract checks, dependency checks, operational probes or reproducible review procedures. Prefer executable architectural fitness tests wherever feasible. Examples include unattended inbound ingestion, canonical track identity, authentication boundaries and storage mount-loss recovery. An assertion that the code compiles is not sufficient verification of an architectural guarantee.

## 10. ADR index

This is the complete authoritative index. Every real ADR appears exactly once, ordered numerically, regardless of status. The template is excluded. It is checked by `scripts/adr.py`; keep it consistent with the records in the same change.

<!-- ADR-INDEX:BEGIN -->
| ADR | Title | Status | Scope / qualification |
|---|---|---|---|
| [ADR-0001](0001-distribution.md) | Single official distribution across four separate repositories | Superseded | platform; distribution, repository; replaced by ADR-0003; historical record only |
| [ADR-0002](0002-origin-and-storage.md) | Candidate same-origin edge and storage layout | Accepted | platform; distribution, infrastructure, api, admin-ui, auth-ui, cli; revised and accepted 2026-12-05 as the minimum boundary; deferred items remain separate |
| [ADR-0003](0003-single-repository-consolidation.md) | Consolidate the four components into one repository | Accepted | platform; repository, distribution, api, admin-ui, auth-ui, cli; accepted by the owner 2026-12-01 |
| [ADR-0004](0004-automatic-ingest.md) | Automatic ingestion from reserved inbound drop directories | Accepted | cross-component; api, infrastructure; accepted 2026-08-10, recorded 2026-12-03 |
| [ADR-0005](0005-dynamic-playlist-management.md) | Integrated dynamic playlist management | Accepted | cross-component; admin-ui, api, auth-ui, cli; revised and accepted 2026-12-05; API-first UI acceptance gates and feature-flag rollout |
| [ADR-0006](0006-flat-adr-directory-governance.md) | Single flat ADR directory and mandatory ADR governance | Accepted | platform; repository, api, admin-ui, auth-ui, cli, distribution; owner-directed governance decision 2026-12-05 |
| [ADR-0007](0007-canonical-catalog.md) | Canonical Catalog and shared membership | Accepted | platform; api, admin-ui, cli; legacy record; approval provenance exception |
| [ADR-0008](0008-headless-services-and-storage-boundary.md) | Headless applications and the database boundary | Accepted | platform; api, admin-ui, auth-ui, cli; legacy record; approval provenance exception |
| [ADR-0009](0009-storage-and-ingestion.md) | Physical storage and recoverable ingestion | Accepted | platform; api, cli; legacy record; amended by ADR-0013 and ADR-0014 |
| [ADR-0010](0010-native-authentication.md) | Native authentication and separate account UI | Accepted | platform; api, auth-ui, cli; legacy record; protocol implementation gates remain open |
| [ADR-0011](0011-query-and-user-state.md) | MQL and portable canonical user state | Accepted | platform; api, admin-ui, cli; legacy record; amended by ADR-0014 |
| [ADR-0012](0012-operations-and-delivery.md) | Durable operations and a practical development cycle | Accepted | platform; api, admin-ui, cli; legacy record; amended by ADR-0014 |
| [ADR-0013](0013-quality-assessment.md) | Deterministic quality assessment and independent reconciliation | Accepted | platform; api; legacy record; amends ADR-0007 and ADR-0009 |
| [ADR-0014](0014-reporting-by-design.md) | Statistics and reporting captured at the source | Accepted | platform; api, admin-ui, cli; legacy record; amends ADR-0009, ADR-0011 and ADR-0012 |
| [ADR-0015](0015-browser-session-boundary.md) | Browser cookie sessions and native bearer sessions | Accepted | cross-component; api, admin-ui, auth-ui; legacy record; refines ADR-0010 |
| [ADR-0016](0016-ecosystem-versioning.md) | Ecosystem release versioning | Accepted | platform; api, admin-ui, auth-ui, cli, distribution; legacy record |
| [ADR-0017](0017-session-refresh.md) | Session refresh for long-lived playback | Accepted | cross-component; api, auth-ui, cli; legacy record; approval provenance exception; formerly a duplicate API ADR 0008 |
| [ADR-0018](0018-ingestion-pipeline-as-built.md) | Ingestion pipeline as built | Accepted | component; api; as-built description accepted 2026-12-05 after verification; no new architecture authorized |
| [ADR-0019](0019-mql-engine-as-built.md) | MQL engine as built | Accepted | component; api; as-built description accepted 2026-12-05 after verification; no new architecture authorized |
| [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Dynamic playlist definitions, lifecycle and management authority | Accepted | component; api; accepted 2026-12-05; implementation and exact API contract remain separate |
| [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Bounded dynamic playlist evaluation sessions | Accepted | component; api; accepted 2026-12-05; tables, limits and qualification remain separate |
| [ADR-0022](0022-community-rating-membership.md) | Consent-based community rating membership in MQL | Accepted | component; api; accepted 2026-12-05; opt-in false by default; no listener consent inferred |
| [ADR-0023](0023-dynamic-playlist-interchange.md) | Dynamic playlist definition interchange and evaluated snapshots | Accepted | cross-component; api, cli; accepted 2026-12-05; no uploaded SQL execution |
| [ADR-0024](0024-api-only.md) | API-only CLI | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0025](0025-contract-first.md) | Upstream contract authority | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0026](0026-security-and-portability.md) | Secure, recoverable portability | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0027](0027-native-cli.md) | Native Rust, minimal runtime surface | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0028](0028-legacy-schema-verification.md) | Legacy schema-1 verification by observed evidence | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0029](0029-openapi-client.md) | Handwritten typed client over the pinned OpenAPI artifact | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0030](0030-device-auth-and-credential-store.md) | C4 device authorization and OS credential storage | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0031](0031-generated-operation-catalog.md) | Generated operation catalog for the pinned surface | Accepted | component; cli; legacy record; approval provenance exception |
| [ADR-0032](0032-boundary.md) | Independent UI, API-owned identity | Accepted | component; auth-ui; legacy record; approval provenance exception |
| [ADR-0033](0033-web-stack.md) | Typed React frontend, static same-origin delivery | Accepted | component; auth-ui; legacy record; approval provenance exception |
| [ADR-0034](0034-browser-security.md) | Deliberate email confirmation and reviewed device consent | Accepted | component; auth-ui; legacy record; approval provenance exception |
| [ADR-0035](0035-contract-verification.md) | Pinned API artifact and browser-to-CLI proof | Accepted | component; auth-ui; legacy record; approval provenance exception |
| [ADR-0036](0036-passkey-browser-boundary.md) | Passkey browser boundary | Accepted | component; auth-ui; legacy record; approval provenance exception |
| [ADR-0037](0037-release-versioning.md) | CalVer release versioning and contract declaration | Accepted | component; auth-ui; legacy record; approval provenance exception |
| [ADR-0038](0038-per-request-summary-deduplication.md) | Per-request summary deduplication for dynamic playlist protocol lists | Accepted | component; api; amends ADR-0021 summary planning |
| [ADR-0039](0039-entity-artist-release-listener-state.md) | Entity-level Artist and Release listener state | Accepted | cross-component; api, cli, admin-ui; accepted 2026-12-05; favorite/rating facts and lists |
| [ADR-0040](0040-mql-artist-release-listener-state.md) | Artist and Release listener state in MQL | Accepted | component; api; accepted 2026-12-05; Track-scoped related-entity fields |
| [ADR-0041](0041-portable-entity-listener-state.md) | Portable Artist and Release listener state | Accepted | cross-component; api, cli; accepted 2026-12-06; optional document arrays and entity plan kinds |
| [ADR-0042](0042-entity-dislikes-and-pins.md) | Entity dislikes and listener pins | Accepted | cross-component; api, cli, admin-ui; accepted 2026-12-06; Artist/Release dislikes and Track/Artist/Release pins |
| [ADR-0043](0043-instance-wide-statistics-surface.md) | Instance-wide catalog and qualified-play statistics | Accepted | component; api; accepted 2026-12-12; listener-authenticated instance-wide statistics with the qualified-live-play definition; ADR-0014 coverage metadata follow-up |
| [ADR-0044](0044-external-postgresql.md) | External PostgreSQL as a first-class deployment mode | Accepted | platform; distribution, infrastructure, api; owner-directed 2026-12-06; bundled remains default; external lifecycle owned by the installation owner |
| [ADR-0045](0045-product-version-tracks-api.md) | Product version tracks the API version | Accepted | platform; distribution, api; owner-directed 2026-12-06; root VERSION and lock distribution_version equal the API SemVer; UI/CLI keep CalVer |
| [ADR-0046](0046-reverse-proxy-front.md) | Reverse-proxy front edge mode | Accepted | platform; distribution, infrastructure, api; owner-directed 2026-12-06; opt-in plain HTTP edge behind an operator TLS proxy; bundled TLS edge remains default |
| [ADR-0047](0047-inbound-sibling-of-volume.md) | Inbound drop root is a sibling of the volume mount | Accepted | platform; api, infrastructure; owner-directed 2026-12-06; inbound bound at /media/inbound next to /media/library; library root stays managed-only |
| [ADR-0048](0048-administrative-catalog-deletion.md) | Administrative catalog deletion | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-06; Artist/Release/Track hard deletion with explicit cascades |
| [ADR-0049](0049-account-profile-and-avatar.md) | Account profile editing and custom avatars | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-06; account artwork owner kind and account-scoped routes |
| [ADR-0050](0050-inbound-video-handling.md) | Inbound video handling for automatic ingestion | Accepted | cross-component; api, distribution; owner-directed 2026-12-06; video-only skip and default-true mixed-folder deletion |
| [ADR-0051](0051-auto-ingest-quiescence-gate.md) | Automatic ingestion enqueues only after observed quiescence | Accepted | cross-component; api; owner-directed 2026-12-07; enqueue only after the content signature is unchanged across two consecutive scans |
| [ADR-0052](0052-membership-variant-conflict-review.md) | Membership slot variant conflicts enter the review queue | Accepted | component; api; owner-directed 2026-12-07; occupied (release, disc, position) slot held by a different Track opens ingest.membership_variant_conflict; resolved case subsumes |
| [ADR-0053](0053-release-completeness-report.md) | Release completeness is a persisted observation and a Reports view | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-07; source_observation persisted at ingest; admin reports completeness view with CSV |
| [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Legacy multi-image artwork ingestion with artwork roles | Accepted | component; api; accepted 2026-12-12; artwork role column stores additional legacy imagery without replacing primary artwork; Admin UI gallery follow-up |
| [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Fair bounded auto-ingest scans | Accepted | component; api; accepted 2026-12-12; scan budgets truncate fairly instead of failing the whole scan |
| [ADR-0056](0056-auto-variant-conflict-resolution.md) | Auto-resolution of membership variant conflicts | Accepted | component; api; owner-directed 2026-12-08; identity-first auto-routing (replace/merge/quarantine) replaces the human-review default |
| [ADR-0057](0057-self-or-administrator-account-profile.md) | Self-or-administrator account profile surface | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-09; self route plus admin_accounts administrator view; Admin UI boundary unchanged |
| [ADR-0058](0058-release-edition-folding.md) | Canonical release identity with edition-suffix folding | Accepted | component; api; owner-approved and owner-amended 2026-12-10; canonical match key folds edition duplicates; fold and catalog-wide normalization keep the original studio title, re-issues contribute better audio and appended tracks only |
| [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Same-slot preferred-audio quality upgrade | Accepted | component; api; accepted 2026-12-09; same-slot higher-quality re-ingest upgrades preferred_asset_id under the ADR-0056 quality tuple; implemented and API-precheck verified 2026-12-09 |
| [ADR-0060](0060-source-digest-exact-byte-reuse.md) | Pre-normalization source digest tracking for exact-byte reuse | Accepted | component; api; accepted 2026-12-09; derived source-digest lookup lets identical non-MP3 re-imports reuse the committed asset; implemented and API-precheck verified 2026-12-09 |
| [ADR-0061](0061-track-edition-suffix-folding.md) | Canonical Track title edition-suffix folding | Accepted | component; api; accepted 2026-12-09; conservative remaster/reissue strip with protected performance markers; implemented and API-precheck verified 2026-12-09 |
| [ADR-0062](0062-extended-release-edition-folding.md) | Extended release edition folding and creation-time studio-title normalization | Accepted | component; api; accepted 2026-12-09; bracketed/dash suffixes plus guarded reissue-year (D2b) and creation-time title normalization; implemented and API-precheck verified 2026-12-09 |
| [ADR-0063](0063-artist-relationships.md) | Artist relationships and relationship-aware Artist discovery | Accepted | cross-component; api, admin-ui, cli; accepted 2026-12-10; distinct canonical Artist entities with factual Artist-to-Artist relationships and deterministic bounded 1-hop search |
| [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Automatic ingestion cleans up fully ingested release directories | Accepted | component; api; accepted 2026-12-11; owner-directed post-consume ancestor cleanup consumes media-free release ancestors so multi-disc drops leave no residue |
| [ADR-0065](0065-automatic-cover-detection-release-root.md) | Automatic cover detection searches the release root of nested watcher candidates | Accepted | component; api; accepted 2026-12-11; owner-directed coverRoots payload plus direct-children cover search so multi-disc drops pick up release-root artwork; amended by ADR-0066 |
| [ADR-0066](0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md) | Automatic ingestion attaches numbered band photographs as artist artwork | Accepted | component; api; accepted 2026-12-11; owner-directed watcher-path artist-artwork attachment with numbered band photograph naming, primary promotion and cover-root direct-children search; amends ADR-0065 |
| [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Drop janitor with signature-bound processing receipts | Accepted | component; api; accepted 2026-12-11; owner-directed drop janitor with signature-bound processing receipts, a layered fail-closed safety model and a report-only rollout reclaims processed drop residue, empty directories and sidecars without blanket deletion |
| [ADR-0068](0068-dsf-dsd-source-conversion.md) | DSF (DSD) source support for ingestion conversion | Accepted | component; api; owner-directed 2026-12-11; DSF is accepted release audio, verified like FLAC/WAV, normalized to the MP3 320/48k profile and classified as verified lossless |
| [ADR-0069](0069-track-metadata-editor-and-tag-write-back.md) | Full Track metadata editing with media tag write-back | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-12; one canonical Track/Release/membership editor and an immutable media-asset revision carrying the projected ID3 tags |
| [ADR-0070](0070-existing-account-invitation-reissue.md) | Replacement enrollment invitation for an existing never-enrolled account | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-12; re-issue a one-time enrollment token for the same account, restricted to accounts with no verified sign-in path |
| [ADR-0071](0071-native-playback-presence.md) | Native playback presence and unknown-duration Now Playing fallback | Accepted | cross-component; api, admin-ui; accepted 2026-12-12; authenticated native stream refresh, lenient OpenSubsonic now-playing parsing and grace-only expiry for an unknown duration |
| [ADR-0072](0072-review-queue-linked-track-deletion.md) | Review-queue bulk deletion with linked Track evidence | Accepted | cross-component; api, admin-ui, cli; accepted 2026-12-12; nullable review-to-Track link, ADR-0048 cascade deletion and derived Release incompleteness |
| [ADR-0073](0073-read-only-configuration-and-doctor.md) | Read-only configuration view, System Doctor and a default administrator security inbox | Accepted | cross-component; api, admin-ui, cli; accepted 2026-12-12; redacted environment projection, bounded connectivity checks and warning-level in-app defaults; V03 bootstrap coverage follow-up |
| [ADR-0074](0074-artist-merge-with-release-mapping.md) | Administrative Artist merge with explicit Release mapping | Accepted | cross-component; api, admin-ui, cli; owner-directed 2026-12-12; explicit source-to-target Release mapping, quality-aware same-title Track consolidation, full state transfer and one-way audited hard delete; migration 0104, full gate passed, Admin UI Playwright e2e remains a local gap |
| [ADR-0075](0075-release-approval-evidence-and-complete-check-verification.md) | Recorded owner approval and complete check verification for every release | Accepted | platform; distribution, repository; owner-directed 2026-12-13; a release proceeds only from committed owner approval evidence and is complete only when every workflow run for the release commit succeeds |
| [ADR-0076](0076-wavpack-source-and-dsd-duration-tolerance.md) | WavPack as an accepted lossless source and a truthful DSD duration check | Accepted | component; api; owner-directed 2026-12-13; `.wv` is accepted release audio normalized to the MP3 profile and classified lossless, and DSD sources use a 3 s duration window instead of 750 ms |
| [ADR-0077](0077-extended-source-audio-formats.md) | Extended source audio acceptance and standard MP3 conversion | Accepted | component; api; owner-directed 2026-12-13; adds aac/aiff/alac/ape/dff/m4b/mka/oga/wma beside DSF/WavPack, normalizes all to the MP3 320/48k profile, corrects lossless lineage, bounds long-form work, and excludes VOB/video; WavPack is verified, not re-implemented |
| [ADR-0078](0078-junk-source-deletion-on-ingest.md) | Junk source tracks are deleted during ingestion instead of opening reviews | Accepted | component; api; owner-directed 2026-12-13; undecodable, unsupported and conversion-failed sources (and zero-byte files) are deleted with an audit row rather than queued for review |
| [ADR-0079](0079-spoken-word-exclusion.md) | Spoken-word content (audiobooks and radio plays) is excluded from the music catalog | Accepted | component; api; owner-directed 2026-12-13; `.m4b` is no longer accepted and releases identified as spoken word by title marker or genre tag are skipped with an audit row, never deleted; amends ADR-0077 |
| [ADR-0080](0080-one-placement-per-track-per-release.md) | A Track is placed in a Release at most once | Accepted | component; api; owner-directed 2026-12-13; a canonical Track may have at most one membership per Release, so the duplicate workflow runs on every duplicate instead of only on an occupied slot; refines ADR-0056 |
| [ADR-0081](0081-drop-janitor-resolves-the-watcher-drop-directory.md) | Drop janitor resolves the drop directory from the volume's watcher | Accepted | component; api; owner-directed 2026-12-13; the janitor follows the watcher's drop, defaults an omitted payload value, and reconciles a missing pinned drop once with an `ingest.janitor.repoint` audit while preserving a configured drop that exists |
| [ADR-0082](0082-additive-client-context-mix-filters-and-self-avatar.md) | Additive client context, mix filters and self-service avatar in contract 1.10.0 | Accepted | cross-component; api, cli; owner-directed 2026-12-14; Track display context, mix filters, favorite-Releases listing, self avatar route, portable state references, artwork fallback and capabilities flags added to contract 1.10.0 without removing or redefining anything |
| [ADR-0083](0083-stale-review-reaping.md) | Open reviews whose source evidence vanished are closed automatically | Accepted | component; api; owner-directed 2026-12-14; the daily cleanup job closes reviews older than 7 days whose source path is gone, as rejected with a note and an audit row, bounded per run |
| [ADR-0084](0084-inbound-drop-resolution-outcomes.md) | Inbound drop resolution: ingest music, delete residue, leave video-only directories alone | Accepted | component; api; owner-directed 2026-12-14; three outcomes per drop directory, excluded content deleted rather than kept, known downloader residue dotfiles no longer fail closed, video-only directories untouched; amends ADR-0079 |
| [ADR-0085](0085-robust-release-year-discovery.md) | Robust release-year discovery from sidecars, tags, the directory and its ancestors | Accepted | component; api; owner-directed 2026-12-14; year evidence broadened to (YYYY), trailing brackets, separators and two ancestor directories, always low-confidence after CUE/NFO/tags |
| [ADR-0086](0086-standalone-release-merge.md) | Standalone administrative Release merge | Accepted | cross-component; api, admin-ui; owner-approved 2026-12-14; target Release survives, Track memberships consolidate, Track credits preserved, different main Artists allowed |
| [ADR-0087](0087-featured-artist-title-normalization.md) | Featured-artist extraction from Track titles | Accepted | component; api; owner-approved 2026-12-14; conservative trailing feature clauses, featured credits and bounded Release repair |
| [ADR-0088](0088-single-file-cue-image-splitting.md) | Single-file CUE + image splitting as an operator pre-processing tool | Superseded | component; distribution; owner-directed 2026-12-14; replaced by ADR-0090; historical operator splitter record only |
| [ADR-0089](0089-review-reconciliation.md) | Open reviews are re-evaluated against current ingestion code and close when the source ingests | Accepted | component; api; owner-directed 2026-12-15; bounded reconciliation job re-enqueues ingest for open review sources (change detection + backoff) and a close-on-success primitive closes a source's open reviews when it ingests |
| [ADR-0090](0090-ingestion-owned-cue-splitting-and-sidecar-metadata.md) | Automatic single-file CUE splitting and sidecar metadata completion during ingestion | Accepted | cross-component; api, distribution; owner-directed 2026-12-16; ingestion splits single-file CUE lossless images into tagged 320/48k MP3 Tracks and completes missing metadata from CUE/JSON/M3U/log/text/NFO/tags/filenames/structured directory names; typographic normalization and VA/disc handling; operator splitter retired |
| [ADR-0091](0091-empty-inbound-directory-cleanup-during-ingestion.md) | Empty inbound directories are removed during ingestion scans | Accepted | component; api; owner-directed 2026-12-16; automatic-ingest scans remove truly empty directories bottom-up, bounded and fail-closed while preserving drop root, hidden trees and non-empty parents |
| [ADR-0092](0092-verified-tree-release-verification.md) | Release verification by verified tree and change scope | Accepted | platform; distribution, repository, api, admin-ui, auth-ui, cli; accepted 2026-12-16; aggregate gate, fail-closed change scoping, verified-tree reuse and deterministic lock PR implemented and locally tested; live GitHub release dry-run pending |
| [ADR-0093](0093-inbound-review-and-ingest-diagnostics.md) | Contextual inbound review and ingest diagnostics in the Admin UI | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-16; path-scoped read-only inbound review/job/watcher diagnostics endpoint and contextual Admin UI row badges/dialog |
| [ADR-0094](0094-robust-inbound-source-processing.md) | Robust inbound source processing, reconciliation, operator controls and modular inbound metadata | Accepted | cross-component; api, admin-ui; owner-directed 2026-12-18; revisioned watcher state, reconciliation consumption refresh, retry/ignore actions, modular metadata/inbound components, review deduplication and residual reporting |
| [ADR-0095](0095-public-listener-profiles.md) | Opt-in public listener profiles and self-service profile settings | Accepted | cross-component; api, auth-ui, distribution; owner-directed 2026-12-18; public profile key and verified-email URLs, anonymized public projection, owner visibility/email/URL/avatar controls, additive contract and no Admin UI editor |
| [ADR-0096](0096-public-https-artwork-image-fetch.md) | Public HTTPS image URL fetching for catalog artwork | Accepted | cross-component; api, admin-ui, cli, distribution; owner-directed 2026-12-18; public HTTPS artwork URLs work by default with SSRF, redirect, size and decode safeguards; optional configured allowlist restricts hosts |
| [ADR-0097](0097-extensible-metadata-discovery-and-canonical-sidecar-document.md) | Extensible metadata discovery and the canonical sidecar document | Accepted | cross-component; api, cli, distribution; owner-directed 2026-12-19; one bounded parser and resolution framework feeds ingestion and local diagnostics through a non-authoritative v2 document |
| [ADR-0098](0098-release-aliases-are-discovery-metadata.md) | Release aliases are administrative discovery metadata | Accepted | cross-component; api, admin-ui; owner-approved 2026-12-19; scoped alternate names for native Release search, with no identity, ingestion or merge-resolution authority |
| [ADR-0099](0099-administrative-sidecar-file-inspector.md) | Administrative File Inspector for bounded sidecar inspection | Accepted | cross-component; api, admin-ui; owner-approved 2026-12-19; transient server-side parsing with ingest parsers, bounded upload and no storage, logging or catalog effect |
| [ADR-0100](0100-artwork-discovery-and-replacement.md) | Purpose-aware artwork discovery, durable requests and conditional publication | Accepted | cross-component; api, admin-ui, cli; owner-directed 2026-12-20; local recovery independent of audio acceptance, durable conditional artwork work, worker-only configured providers and nightly discovery |
| [ADR-0101](0101-configurable-maximum-artwork-image-size.md) | Configurable maximum artwork image size | Accepted | cross-component; api, admin-ui, cli, distribution; owner-directed 2026-12-22; validated per-server `MELODEE_ARTWORK_MAX_BYTES` with 50 MiB default, capability discovery, API authority and matching bundled edge bound; amends ADR-0049 and ADR-0096 |
| [ADR-0102](0102-catalog-curation-without-recent-auth-step-up.md) | Catalog curation and merges do not require recent-authentication step-up | Superseded | component; api; owner-directed 2026-12-22; catalog curation, merge, lock, alias, review and artwork mutations require an authenticated session with the governing capability rather than five-minute step-up; superseded by ADR-0110 removing step-up everywhere |
| [ADR-0103](0103-bounded-revalidated-redirects-for-manual-artwork-url-fetch.md) | Bounded hop-revalidated redirects for manual artwork URL fetching | Accepted | component; api; owner-directed 2026-12-22; manual artwork URL fetch follows up to 5 redirects while revalidating HTTPS, credentials, optional allowlist, public-IP DNS and pinned sockets on every hop; amends ADR-0096 |
| [ADR-0104](0104-local-musicbrainz-postgresql-mirror.md) | Optional local MusicBrainz PostgreSQL mirror for metadata, artwork and operator lookup | Accepted | cross-component; api, admin-ui, distribution; owner-directed 2026-12-22; optional separate non-backed-up PostgreSQL database on existing server synced from MetaBrainz dumps for local artist/release lookup, ingestion metadata enrichment and Cover Art Archive discovery; refines ADR-0100 |
| [ADR-0105](0105-additive-native-playlist-counts-random-paging-and-playback-presence.md) | Additive native playlist counts, seeded random paging and explicit playback presence | Accepted | cross-component; api, admin-ui; owner-approved plan 2026-12-22; opt-in bounded dynamic playlist counts, deterministic seeded Track paging with bound cursors, and occurrence-aware native presence with played time and tombstones; presence never creates a play |
| [ADR-0106](0106-curation-reference-and-collection-model.md) | Curation reference identity and collection ownership | Accepted | cross-component; api, admin-ui, cli; owner-directed 2026-12-24; durable references, reversible merge/split, synchronous catalog-link repointing and completeness-coupled collection/reconciliation |
| [ADR-0107](0107-curation-import-and-url-fetch-policy.md) | Curation import and bounded public HTTPS fetch policy | Accepted | cross-component; api, cli, distribution; owner-directed 2026-12-24; env-only fetch policy, hop-revalidated DNS-pinned requests, static parsers, review-first trust and portable exchange |
| [ADR-0108](0108-acclaim-scoring-and-generations.md) | Acclaim scoring, competition ranking and atomic score generations | Accepted | component; api; owner-directed 2026-12-24; pure-integer 256-bit arithmetic into BIGINT micro-points, scope-aware competition ranking, immutable generations and count Accolades |
| [ADR-0109](0109-curation-admin-surface-and-contracts.md) | Curation administrative API, contracts and consumer surfaces | Accepted | cross-component; api, admin-ui, cli; owner-directed 2026-12-24; additive admin operations, capability/scope enforcement, lockstep contracts, and approved Curation/report UI without a listener surface |
| [ADR-0110](0110-remove-recent-authentication-step-up.md) | Remove five-minute recent-authentication step-up across API endpoints | Accepted | component; api; owner-directed 2026-12-25; remove 5-minute recent-auth step-up everywhere while preserving active interactive-session, CSRF/origin and capability checks; supersedes ADR-0102 |
<!-- ADR-INDEX:END -->

### Migration status (completed 2026-12-05)

The previous layout used `design/adr/` with component directories for API, CLI and
Auth UI. The migration required by this policy has been completed:

1. **Inventory and mapping.** All former records and indices were inventoried,
   including `api/design/DECISIONS.md`, component documentation, scripts, tests
   and historical evidence. The durable mapping is in
   [`design/evidence/adr-migration/CROSSWALK.md`](../evidence/adr-migration/CROSSWALK.md)
   and its machine-readable companion
   [`crosswalk.json`](../evidence/adr-migration/crosswalk.json). Every migrated
   component record carries its old component-qualified identifier in
   `legacy_ids`; the preserved root records carry their old paths.
2. **Global numbering.** Root identifiers `0001`–`0005` were preserved. The
   owner-directed flat-directory governance decision is `ADR-0006`. Component
   records were allocated `0007`–`0037` deterministically in repository component
   order (`api`, `cli`, `auth-ui`) and then by original component number. No
   identifier was reused.
3. **Normalization and history.** Every record now follows
   [`0000-template.md`](0000-template.md). Original decision substance, historical
   status, recorded dates and approval provenance were preserved where present.
   Unknown legacy metadata was recorded as `null`, not fabricated; `118` unverified
   approval fields across `26` records are tracked in
   [`legacy-exceptions.json`](../evidence/adr-migration/legacy-exceptions.json)
   with an owner resolution path. Unresolved proposals remain `Proposed`.
4. **References.** Active links, decision references, every `AGENTS.md`,
   documentation, the CLI gate script and the API manifest were repointed to the
   canonical records. Historical evidence retains its original decision wording;
   link targets and identifier labels were repointed to the canonical records
   where necessary. Qualification snapshots remain untouched.
5. **Old structures removed.** `design/adr/`, its component subdirectories and
   their per-component indices were removed. No component or alternative ADR
   directory remains.
6. **Governance decision.** The owner-directed flat-directory decision is recorded
   as [ADR-0006](0006-flat-adr-directory-governance.md), with its approval
   provenance in
   [`OWNER-DECISION.md`](../evidence/adr-migration/OWNER-DECISION.md).
7. **Validation and review.** `scripts/adr.py` implements the local checks and is
   invoked by the root quality gate. Its positive and negative tests are in
   `tests/test_adr.py`. The remaining limitation is explicit: automated checks
   verify structure, consistency and testable relationships, not the semantic
   correctness of a decision or the authenticity of a claimed approval. Owner and
   independent review remain required.

All future work MUST follow this policy. Migration exceptions are limited to
preserving historical records and evidence, are explicitly enumerated and
tracked, and do not authorize new noncanonical ADRs, invented history or
unapproved architectural changes.
