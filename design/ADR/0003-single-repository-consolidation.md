# ADR 0003 — Consolidate the four components into one repository

Status: accepted by the owner, 2026-12-01.

## Context

The API, Admin UI, Auth UI and CLI were four independent repositories plus this
distribution repository. The owner decided to consolidate the sources into
`melodee-project/melodee`, reset the Git history, establish a single `v1.0.0`
engineering baseline and delete the four superseded repositories.

## Decision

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

## Consequences

- One repository, one commit history, one contract authority, one acceptance
  process; cross-component changes are atomic.
- The repository is larger and CI uses path filters to keep component jobs
  focused. Components remain independently deployable: no all-in-one image,
  no shared runtime, no new orchestration layer.
- The independent-review remediation backlog and historical review evidence stay
  private and outside this repository.
