---
title: "API contract compatibility"
sidebar_label: "Contract compatibility"
slug: "/melodee-api/contract-compatibility/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-api" data-source-path="api">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/api">melodee-project/melodee</a> under <code>api/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>1.7.0</code>. License MIT. Status: distribution 1.7.0 candidate; container image published to GHCR with a registry-confirmed pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

This guide is the practical decision table for classifying a change to the
published native API. It summarizes and applies
[ADR-0016](https://github.com/melodee-project/melodee/blob/main/design/ADR/0016-ecosystem-versioning.md); it does not create a
new rule and does not override that Accepted record. The authoritative artifact
and its provenance are the only source of current surface facts:

- [`openapi/v1/openapi.json`](/api-reference/)
- [`openapi/v1/PROVENANCE.json`](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/PROVENANCE.json)

Always read those files instead of copying version, count or digest values from a
document. The URL major is `/api/v1`.

## 1. The rule in one paragraph

`PATCH` is a backward-compatible correction, `MINOR` is a backward-compatible
addition, and `MAJOR` is a breaking change. Breaking means a removed operation,
an incompatible schema change, or incompatible authentication/authorization
semantics. A MAJOR change requires a new URL major (`/api/v2`). A published
`/api/v1` operation is never removed or redefined in place. Additive changes must
remain usable by an existing client that ignores unknown fields and tolerates
unknown enum values; when that is not true, the change is not automatically
MINOR.

## 2. Classification decision table

| Change | ADR-0016 class | Breaking? | Required evidence | Notes |
|---|---|---|---|---|
| Remove an operation, path, or documented required capability | MAJOR | Yes | Contract diff, consumer re-vendor, strict-consumer review, migration note, owner decision, new URL major | Never remove under `/api/v1`. |
| Remove or narrow a response field, parameter, or accepted value | MAJOR | Yes | Same as removal | Includes making an optional field required, changing a type, or changing documented semantics. |
| Incompatible response schema change (retype, remove, re-narrow, change meaning) | MAJOR | Yes | Same as removal | A nullable-to-non-null change can break decoders even if the field remains. |
| Incompatible request schema change (new required field, removed accepted field, changed type) | MAJOR | Yes | Same as removal | Existing clients cannot send the new required value. |
| Change authentication scheme, credential kind, or authorization/scope semantics | MAJOR | Yes | Contract diff, `tests/security.rs` review, consumer re-vendor, migration note, owner decision | A narrower scope is breaking even if the operation remains. |
| Add an operation | MINOR | No | Artifact update, re-vendor, regenerate bindings, operation inventory, contract test | New operationId must be unique and mounted. |
| Add an optional field or optional parameter | MINOR | No | Artifact update, re-vendor, regenerate bindings, strict-consumer test | Unknown response fields must be ignored; missing optional fields and `null` are meaningful. |
| Add an enum value | **Owner decision required** | Potentially | Artifact update, re-vendor, strict-consumer review, recorded owner decision | See §4. Do not silently classify. |
| Add a required response field | **Owner decision required** | Potentially | Artifact update, re-vendor, strict-consumer review, recorded owner decision | See §4. Do not silently classify. |
| Change behavior without changing the schema | MAJOR if incompatible; PATCH if it restores the documented behavior | Depends | Contract diff plus behavioral tests; owner decision for a semantic change | A bug fix that restores approved behavior is PATCH. A new behavior is not. |
| Metadata-only change (summary, description, tags, examples, contact) | PATCH | No | Artifact update, `make contracts-generate`, `make contracts-check` | No wire behavior change. |
| Documentation-only correction | No version bump | No | `make static` and the relevant docs gate | Do not change the artifact, code, versions or behavior. |

The current artifact's `info.version` is the value that must match `VERSION` and
the Cargo package version. Use [`openapi/v1/PROVENANCE.json`](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/PROVENANCE.json)
for the current digest and counts.

### Current candidate additions (1.7.0)

The unpublished 1.7.0 feature candidate adds nine administrative operations under
`/api/v1`; each is an additive MINOR operation, not a published release:

1. `POST /api/v1/admin/reviews/bulk-delete` (ADR-0072, **Accepted**)
2. `POST /api/v1/admin/artists/{artist_id}/merge/preview` (ADR-0074, Accepted)
3. `POST /api/v1/admin/artists/{artist_id}/merge` (ADR-0074, Accepted)
4. `GET /api/v1/admin/artist-merges` (ADR-0074, Accepted)
5. `GET /api/v1/admin/artist-merges/{merge_id}` (ADR-0074, Accepted)
6. `GET /api/v1/admin/reports/releases/missing-artwork` (ADR-0054/ADR-0066)
7. `GET /api/v1/admin/reports/artists/missing-artwork` (ADR-0054/ADR-0066)
8. `GET /api/v1/admin/configuration` (ADR-0073, **Accepted**)
9. `GET /api/v1/admin/doctor` (ADR-0073, **Accepted**)

The same candidate adds optional review fields (`reasonCounts` and `openTotal` on
`GET /api/v1/admin/reviews`) and the catalog metric
`tracksWithoutPreferredAsset`. These are additive response fields under the
MINOR/optional-field rule; strict consumers must ignore unknown fields. Native
playback presence and the falsey `submission` interpretation are behavioral
additions recorded by ADR-0071 (**Accepted**), not a new wire schema.

**Owner-accepted lookup change.** ADR-0074's Artist merge hard-deletes the source
Artist and absorbed source Releases with **no redirect**, unlike the Track
merge/split model (ADR-0007), which retains merge/split provenance, an identity
redirect and a supported reversal/split. There is no Artist-merge redirect, no
reversal and no split: old source IDs return `404`, and moved Release mappings
are recorded only in the saved merge report. This is an owner-accepted lookup
change; clients must refresh stored Artist/Release references after a merge.
ADR-0071, ADR-0072 and ADR-0073 are **Accepted** (owner approved all ADRs on 2026-12-12);
ADR-0069, ADR-0070 and ADR-0074 are Accepted.

## 3. Evidence required for each class

### Removed, narrowed, or incompatible change

1. Produce a machine-readable old-to-new diff. The checked-in tools
   (`api/scripts/openapi_diff.py` and `cli/scripts/openapi-diff.py`) assume the
   pre-consolidation component checkout where `api/` is the Git root; in this
   monorepo run them from such a worktree, or diff the two `openapi.json`
   documents directly. Retain the resulting JSON/Markdown as evidence.
2. Re-vendor and regenerate every consumer with `make contracts-generate`; the
   generated manifest must be current.
3. Perform a strict-consumer review: identify the clients that decode the
   affected shape and record why the change is or is not breaking for them.
4. Write a migration note for downstream applications, naming the new URL major
   or the required client change.
5. Record the owner decision that authorizes the break. An Accepted ADR naming
   the decision is the durable approval artifact.
6. Never publish the break under `/api/v1`. A MAJOR requires `/api/v2`.

### New operation

1. Add the operation to the artifact with a unique `operationId`, explicit
   `security`, declared path parameters and at least the 401/403 responses.
2. Re-vendor and regenerate with `make contracts-generate`.
3. Regenerate the administrative operation inventory
   (`api/scripts/admin_inventory.py`) when the operation is under
   `/api/v1/admin/`.
4. Add a mounted-route/contract parity test and, for an administrative route, a
   behavioral authorization test. The existing
   `tests/contract_api.rs` and `tests/security.rs` checks cover both directions.
5. Add the operation to the changelog and the relevant consumer docs.

### New optional field or parameter

1. Add the optional field/parameter to the artifact and the Rust response.
2. Re-vendor and regenerate with `make contracts-generate`.
3. Add a strict-consumer test that ignores an unknown field and treats a missing
   optional field as absent, not as an error.
4. Confirm that the server does not require existing clients to send the new
   parameter.

### New enum value

1. Add the value to the artifact and the server.
2. Re-vendor and regenerate.
3. Record a strict-consumer review: does the consumer reject unknown values? If
   it does, the change can break it even though the schema is additive.
4. Record the owner decision in the compatibility record (§4). Cite the
   `AutomationScope` precedent if the case genuinely matches it.

### New required response field

1. Add the field to the artifact and confirm the server always emits it.
2. Re-vendor and regenerate.
3. Record a strict-consumer review covering decoders that reject unknown or
   missing fields.
4. Record the owner decision in the compatibility record (§4). Do not assume that
   "the server always emits it" makes the change backward-compatible.

### Metadata-only change

1. Change only documentation metadata (`summary`, `description`, `tags`,
   examples, contact). Do not change `info.version` semantics or any schema.
2. Run `make contracts-generate` and `make contracts-check`. A metadata-only
   artifact edit still changes the digest and must re-vendor every consumer.

## 4. Owner decision required: additive but breaking

Some changes are additive in the schema yet breaking for strict consumers. This
guide deliberately does **not** classify them as MINOR or MAJOR. Record the case,
the consumer evidence and the owner decision; do not silently choose a class.

| Case | Status | Existing precedent |
|---|---|---|
| New enum value that an exhaustive client may reject | Owner decision required | `AutomationScope` expansion was classified MINOR in the independent-audit remediation. The record says exhaustive clients must treat unknown scope values as unsupported. That is one accepted precedent for a documented problem scope, not a general rule for every enum. |
| New required response field that a strict decoder may reject | Owner decision required | No accepted precedent in this repository. `TrackDetail` additive fields were deliberately made optional for strict legacy decoders during the 1.0.1 → 1.1.0 remediation; that is evidence for preferring optional fields, not an authorization to add a required one. |
| New required request field | Owner decision required | No accepted precedent. Existing clients cannot send it; treat as MAJOR unless the owner records a migration plan. |
| Behavior change with an unchanged schema | Owner decision required | A bug fix that restores already-documented behavior is PATCH; a new or incompatible behavior is not. Record which one it is. |
| Narrower authentication/authorization semantics with an unchanged operation shape | MAJOR under ADR-0016 | A scope or credential narrowing is incompatible even though the schema is unchanged. |

Record an owner decision as a short, durable note in the change's design evidence
or ADR. It must name:

- the exact change and affected operations/schemas;
- the consumer evidence that makes the case additive or breaking;
- the chosen class and, if MINOR is chosen, why strict consumers remain usable;
- the approving owner and the durable instruction reference.

Until the decision is recorded, do not publish the change under `/api/v1`. An
unresolved gray-area change is not a PATCH, not a MINOR and not a silent MAJOR.

## 5. Gates and evidence commands

| Check | Command | What it proves |
|---|---|---|
| Contract validation, re-vendor and generated consumers | `make contracts-generate` | Artifact syntax, consumer bytes, generated bindings and manifest agree |
| Drift check | `make contracts-check` | Every vendored copy is byte-identical and generated output is current |
| Version consistency | `make versions` | Root/API/UI/CLI versions, lock, artifact and docs agree |
| Contract diff | Historical diff tool from a component worktree, or a direct JSON diff | Added/removed/changed paths, operations and schemas |
| API contract tests | `make -C api test-contract` | Served artifact, version header, ETag and route/artifact parity |
| API security inventory | `make -C api test-api` (or the security suite target) | Every administrative operation is capability/scope classified |
| Documentation links | `make static` | Relative Markdown links and nginx configuration resolve |

A green contracts or version check is not a compatibility verdict. It proves
mechanical consistency, not that a consumer can still decode the result.

## 6. Review checklist

- [ ] The governing ADR is named (normally ADR-0016; a new decision ADR for a
      gray-area case).
- [ ] The class is PATCH, MINOR or MAJOR, or the case is explicitly recorded as
      owner-decision-required.
- [ ] A machine-readable old-to-new diff is attached.
- [ ] Every consumer was re-vendored and regenerated; no vendored or generated
      file was hand-edited.
- [ ] The strict-consumer impact is recorded for enum, required-field and
      auth/scope changes.
- [ ] `make contracts-generate`, `make contracts-check`, `make versions` and
      the relevant component gate passed.
- [ ] No published `/api/v1` operation was removed or redefined in place.
- [ ] A breaking change names its new URL major and downstream migration note.
