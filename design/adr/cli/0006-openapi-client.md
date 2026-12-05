# ADR 0006 — Handwritten typed client over the pinned OpenAPI artifact

Status: accepted for C3. Refines [ADR 0002](0002-contract-first.md).

## Context

The upstream native API now publishes an authoritative OpenAPI 3.1 artifact
(contract `1.0.1`, URL major `1`). C3 needs a small surface: liveness, contract
and capability negotiation, search, Artist/Release/Track browsing and
inspection, and account favorite list/show/add/remove. The rest of the published
artifact (play events, automation-token management, passkey sign-in) is outside
this packet.

## Decision

- Vendor the exact artifact, pin its SHA-256 and validate it in the gate.
- Implement the C3 surface as **strongly typed, handwritten Rust** using the
  existing `serde`/`reqwest` stack. Every path, query parameter and required
  response field is taken from the artifact. Unknown response fields are ignored
  per the upstream compatibility policy.
- Verify the link between artifact and server at qualification time: the live
  suite compares served `/api/v1/openapi.json` bytes with the pinned artifact and
  checks the contract version/major.
- Reject a different URL major, an older contract version, unsupported
  operations and malformed responses with actionable contract errors.
- Keep transport limits, no-redirect policy, TLS verification and bearer-only
  credential handling unchanged.

## Rejected alternatives

- **Generated client:** no reviewed/pinned generator is part of the toolchain;
  a generated crate would add a large, opaque diff and a new build dependency for
  thirteen operations. It would also need the same contract/drift checks anyway.
- **Untyped JSON forwarding:** would not enforce required fields, typing or
  version negotiation, and would leak server shapes into ad-hoc output.
- **Inventing routes or fields for missing server behavior:** rejected; C3 uses
  only the published operations.

## Consequences

Adding another published operation means extending the typed DTOs/client and the
contract test. A broad admin surface or a larger generated client remains a
future decision, not a reason to weaken this slice. The former upstream mismatch
where a Release membership track was declared as full `Track` but serialized as
`{id,title}` was corrected by an earlier development revision and retained in 1.0.0; the client now models the
published `TrackRef {id,title}` and still never fabricates favorite/duration
values.
