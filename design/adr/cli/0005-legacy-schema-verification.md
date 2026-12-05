# ADR 0005 — Legacy schema-1 verification by observed evidence

Status: accepted for C2B. Refines [ADR 0001](0001-api-only.md) and
[ADR 0003](0003-security-and-portability.md).

## Context

The authoritative legacy export is a schema-version-1 ZIP with a manifest, twelve
NDJSON members and a single root directory. Upstream design records aggregate
counts but does not publish a row-level producer specification. Seven members are
empty in the authoritative sample, so their row schemas cannot be observed.

## Decision

- Derive the manifest and row schemas only from the authoritative package whose
  SHA-256 matches upstream reference evidence, and record the redacted shape in
  [LEGACY-SCHEMA-1](../../../cli/design/evidence/LEGACY-SCHEMA-1.md).
- Verify every declared SHA-256 and row count, exact row schemas for the five
  observed members, and evidence relationships.
- Fail closed on a non-empty member with no observed schema. Do not infer a
  schema from aggregate counts or from the C# field inventory.
- Keep the command read-only: no canonical resolution, account mapping, apply or
  mutation.
- Never emit credentials, roles, titles, identifiers, usernames or emails. User
  rows are parsed only to validate shape and quarantine credential material.
- State that the manifest is unsigned: integrity proves agreement with the
  manifest, not authenticity.

## Consequences

C2B is useful preparation and rejects corrupt or contradictory packages, but it is
not a migration and cannot accept unsupported future members. C5 apply remains
server-authoritative and requires a published portability contract; a future
non-empty member can be supported only after an authoritative specimen is
inspected and this ADR/dossier is updated.
