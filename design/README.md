# Melodee distribution design

This directory is for engineering work: architecture, contracts, decisions,
implementation plans, qualification and evidence. User-facing docs live in
`../docs/`. The product source for every component also lives in this
repository under `api/`, `admin-ui/`, `auth-ui/` and `cli/`; component engineering
design stays inside each component's own `design/` directory and is never
duplicated here (the Admin UI design system lives only at
`admin-ui/design/design-kit/`; `tests/test_repository_layout.py` guards the
single copy).

Start with `STATUS.md`, `ARCHITECTURE.md`, `COMPONENT-CONTRACTS.md`, `ROADMAP.md`
and `RELEASE.md`. `AGENTS.md` at the root establishes coding-agent guardrails.
Record new decisions under [`ADR/`](ADR/README.md) using its policy and
[template](ADR/0000-template.md), and command evidence under `evidence/`.
