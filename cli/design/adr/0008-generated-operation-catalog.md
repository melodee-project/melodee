# ADR 0008 — Generated operation catalog for the pinned surface

Status: accepted for C6.

## Context

The 1.0.1 contract publishes 183 operations (76 administrative) across catalog,
reporting, jobs, storage, auth, artwork, providers and legacy surfaces. A fully
handwritten route table would drift silently. A full generated SDK would also
introduce generated command/CLI policy that reviewers cannot inspect and would
need a generator dependency far larger than this repository's needs.

## Decision

- Generate a deterministic **operation catalog** from the pinned OpenAPI artifact
  (`src/generated/operations.rs`): operation id, method, path, tag, required
  granular scope, path/query parameters, request/response media and schema names.
  Do not hand-edit this file.
- Keep the command hierarchy, confirmations, output policy and typed request
  construction in reviewed Rust (`src/admin.rs`). This is where destructive
  safeguards, profile/token handling and JSON/CSV/SSE behavior belong.
- Generate route scopes from the same route classes enforced by the API, and
  test that every administrative operation has a named CLI command and scope.
- Provide `admin api OPERATION_ID` as a low-level escape hatch driven by the
  generated metadata; it does not invent routes or bypass `--yes` for non-GET.
- Gate `scripts/generate-openapi-client.py --check`; a contract refresh must
  regenerate and review the diff.

## Consequences

The catalog exposes schema names and media types without claiming generated DTO
coverage for every heterogeneous admin response. Common report/job/storage
request bodies are constructed explicitly and tested; complex rare bodies are
sent as documented JSON where the contract is generic. C6 coverage is machine
checked, not asserted only in prose. A future full SDK generator can replace the
catalog without changing the CLI hierarchy.
