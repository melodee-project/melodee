## Change and motivation

## Architectural impact assessment (mandatory)

- Affected components and architectural boundaries:
- Applicable ADR IDs and requirements reviewed (link the records):
- New or changed architectural decision: `none` / `new` / `superseding` / `uncertain`
- Is a new ADR required? Reason:
- Conflicts, unresolved decisions and approval status:
- Planned architectural or behavioral verification:

> Read the policy in `design/ADR/README.md` and the template in
> `design/ADR/0000-template.md`. A code or configuration change that touches a
> governed area requires this assessment; a new ADR is not required merely to
> pass the gate. An agent must not accept its own Proposed ADR.

## Component / contract impact

## Evidence
- [ ] `make lint` and `make check` executed for every affected component (record unavailable checks)
- [ ] `make adr-check` (included in `make check`) passes; any new or changed ADR is in the single index and the ADR policy is followed
- [ ] `make contracts-check` and `make versions` pass; a contract change updates the API artifact and every consumer in this commit
- [ ] Compose configuration rendered without printing secrets
- [ ] Runtime and upgrade impact assessed; untested items called out
- [ ] No credentials, personal media, unreviewed image pins or real-system access
- [ ] User-facing changes documented in `docs/`; design decisions in `design/`
- [ ] Changelogs updated in this commit for every user-visible, contract, CLI or operational change (`CHANGELOG.md`, `api/CHANGELOG.md`, `cli/CHANGELOG.md` as applicable), or this PR states why no changelog impact applies
- [ ] No image publication, GitHub release, tag or deployment included

## Compatibility, security and rollback
