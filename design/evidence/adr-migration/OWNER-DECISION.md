# Owner decision — single flat ADR directory (2026-12-05)

This file records the project-owner instruction that established
[ADR-0006](../../ADR/0006-flat-adr-directory-governance.md). It is a faithful,
non-sensitive record of the explicit owner direction; it is not an agent
recommendation and does not grant approval for any other decision.

## Instruction

The owner directed a comprehensive repository-wide remediation to bring Melodee
into compliance with the new authoritative ADR governance policy in
`design/ADR/README.md` and `design/ADR/0000-template.md`, specifically:

1. Consolidate all existing ADRs into the single, flat, case-sensitive
   `design/ADR/` directory.
2. Resolve all numbering collisions using a single global numbering sequence.
3. Preserve existing architectural decisions, historical statuses, rationale,
   dates and approval provenance.
4. Normalize existing ADRs to the mandatory template without inventing historical
   information.
5. Populate the complete authoritative ADR index.
6. Update every `AGENTS.md` file and all affected documentation, references,
   scripts and tests.
7. Remove obsolete ADR directories and contradictory governance instructions.
8. Record the owner's explicit decision to adopt a single flat ADR directory as an
   accepted ADR.
9. Implement automated ADR validation, including positive and negative tests, as
   specified in the README.
10. Integrate ADR validation into the existing mandatory repository quality gates.
11. Perform a final independent-style review of the resulting repository
    structure, documentation, validation tooling and architectural governance
    compliance.

The owner stated that the README and template are authoritative requirements, not
suggestions; that no alternative ADR structure may be introduced; that governance
requirements may not be weakened; and that no unrelated application behavior
changes may be made.

## Authority and scope

- **Authority:** project owner.
- **Date:** 2026-12-05.
- **Decision scope:** ADR repository structure and governance enforcement only.
- **Explicitly not authorized by this instruction:** accepting the outstanding
  Proposed ADRs, changing application behavior, publishing images or releases, or
  altering the owner's real library, NAS or production systems.

## Recorded decision

[ADR-0006](../../ADR/0006-flat-adr-directory-governance.md) records the decision as
Accepted with this instruction as its approval reference.

## Legacy approval gaps

The instruction requires preserving existing approval provenance without inventing
missing historical evidence. Legacy records whose original approval authority,
reference or date was not preserved are listed in
[`legacy-exceptions.json`](legacy-exceptions.json) and remain at their recorded
historical status. They are not reapproved or automatically demoted by this
migration. Resolving each gap requires a separate owner confirmation or durable
approval artifact.
