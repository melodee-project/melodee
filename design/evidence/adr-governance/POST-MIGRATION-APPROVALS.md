# Post-migration ADR review and approvals (2026-12-05)

## Owner instruction

The project owner instructed: review all non-accepted ADRs and give feedback; if
an unapproved ADR has low or no risk, approve it; only ask the owner to validate
unapproved ADRs with significant concerns, and on those make suggestions if
approval is not recommended.

This record documents the review. It is governance evidence, not a substitute for
the individual ADR lifecycle metadata.

## Scope

The active non-accepted records at the time of review were:

| ADR | Kind | Disposition |
|---|---|---|
| [ADR-0002](../../ADR/0002-origin-and-storage.md) | deployment/storage decision | **Revised and Accepted 2026-12-05** — minimum boundary; deferred items remain separate |
| [ADR-0005](../../ADR/0005-dynamic-playlist-management.md) | cross-component product/UI decision | **Revised and Accepted 2026-12-05** — dependencies accepted; UI acceptance gates added |
| [ADR-0018](../../ADR/0018-ingestion-pipeline-as-built.md) | as-built | **Accepted** — low risk; description verified |
| [ADR-0019](../../ADR/0019-mql-engine-as-built.md) | as-built | **Accepted** — low risk; description verified |
| [ADR-0020](../../ADR/0020-dynamic-playlist-definitions-and-authority.md) | API decision | **Accepted 2026-12-05** |
| [ADR-0021](../../ADR/0021-bounded-dynamic-playlist-evaluations.md) | API decision | **Accepted 2026-12-05** |
| [ADR-0022](../../ADR/0022-community-rating-membership.md) | API/privacy decision | **Accepted 2026-12-05** |
| [ADR-0023](../../ADR/0023-dynamic-playlist-interchange.md) | API/CLI decision | **Accepted 2026-12-05** |

[ADR-0001](../../ADR/0001-distribution.md) is `Superseded`, not an active
proposal, and was not considered for approval.


## Follow-up owner instruction (2026-12-05)

The owner then instructed: proceed to make the recommended changes on the ADRs
needing approval and approve the ones recommended for approval.

- ADR-0020, ADR-0021, ADR-0022 and ADR-0023 were **Accepted** on 2026-12-05.
  Their recorded implementation conditions remain mandatory work; acceptance is
  not implementation, contract publication, migration or production
  qualification.
- ADR-0002 was **revised** to the minimum deployable boundary recommended in this
  review and then **accepted** on 2026-12-05 after the owner confirmed the revision.
  External proxy/automatic TLS, the Admin UI 8080 contract, multi-architecture/IPv6
  and orchestration remain deferred to separate decisions.
- ADR-0005 was **revised** with API-first sequencing, a UI acceptance matrix,
  Playwright/accessibility/privacy gates and a feature-flag rollout condition and
  then **accepted** on 2026-12-05 after the owner confirmed the revision.

## Approvals

### ADR-0018 — Ingestion pipeline as built (Accepted)

Risk: low. This is a documentation-only as-built description; it authorizes no
new architecture and changes no runtime behavior. The cited evidence was verified:

- `api/src/ingest/pipeline.rs` documents the five recorded stages.
- `api/src/ingest/source.rs` pins the recorded bounds: 2,000 source files, depth 3,
  1,000 cue tracks, 2,000 playlist entries, 4,096 characters per line and 256 KiB
  per sidecar; the accepted extensions are `mp3`, `flac`, `m4a`, `ogg`, `opus`
  and `wav`.
- `api/src/store/auto_ingest.rs` pins the 60-second scan interval.
- The cited commits `0f8cf9c`, `add7e2f`, `5811eab`, `b8deec9`, `f84fbd6`,
  `51a1074` and `a559a9c` exist in this repository.
- Inferred rationale remains labelled; acceptance confirms the description, not
  owner intent or production qualification.

### ADR-0019 — MQL engine as built (Accepted)

Risk: low. Documentation-only as-built description; it authorizes no new
architecture and changes no runtime behavior. The cited evidence was verified:

- `api/src/mql/parser.rs` pins `MQL_VERSION = "mql/1"`, a closed 18-field registry
  and the registry-completeness test.
- `api/src/mql/mod.rs` pins 2,000 query bytes, 100 AST nodes, depth 8, 100 list
  elements and 200 characters per string literal.
- `api/src/mql/compile.rs` pins the 512-character cursor bound and parameterized
  SQL compilation.
- The cited source files and commit `6aec18c` exist; the provenance limitation
  (pre-consolidation history unavailable) remains recorded.
- Inferred rationale remains labelled; acceptance confirms the description, not
  owner intent or production qualification.

## Revised and accepted — prior concerns addressed

### ADR-0002 — Candidate same-origin edge and storage layout

Revised and accepted 2026-12-05 as the minimum boundary. This is a platform-wide deployment and storage decision. Approving it now would
make an unqualified candidate binding and potentially conflict with the current
operational guidance that still lives in `design/ARCHITECTURE.md`,
`design/COMPONENT-CONTRACTS.md` and `design/STATUS.md`.

Concerns:

- No accepted decision on nginx-owned TLS versus a supported external proxy, or
  on certificate/secret lifecycle.
- Long-lived streaming, SSE, byte ranges, WebSocket behavior, health/readiness and
  rate limits are not specified end to end through the edge.
- Host-port policy, database network isolation, IPv6 and multi-arch behavior need
  explicit acceptance criteria.
- Volume mount-loss behavior, first-install migration rollback and backup/restore
  are referenced but not qualified in this record.
- The proposed Admin UI HTTP 8080 contract is not settled.

Suggestions: accept the minimum deployable boundary first (same-origin HTTPS edge,
private database network, persistent volumes, no default credentials, explicit
first-install migration and rollback) and defer external-proxy/automatic-TLS to a
separate decision. Add executable probes for edge routing, header preservation,
database isolation, persistence and restore before acceptance.

**Resolved:** the owner confirmed the revised decision on 2026-12-05.

### ADR-0005 — Integrated dynamic playlist management

Revised and accepted 2026-12-05. This is a large cross-component product/UI decision. It depends on ADR-0020–0023,
all currently Proposed, and its implementation phases are not started.

Concerns:

- Accepting it before the API records would authorize a UI contract that does not
  yet have accepted endpoints, DTOs, error codes or privacy semantics.
- The UI acceptance matrix, empty/error/loading states, accessibility, responsive
  behavior and feature-flag/rollout strategy are described as planned rather than
  accepted.
- Private personal definitions, catalog administration, community consent and
  import/export each need explicit negative tests.

Suggestions: approve ADR-0020–0023 first; freeze the API surface and then accept
ADR-0005 with a UI acceptance matrix, Playwright workflows, both-theme and
keyboard checks, and explicit tests that no private personal definition or
community consent is exposed through administrative views.

**Resolved:** the owner confirmed the revised decision on 2026-12-05.

## Accepted after review — significant but well-specified

These were accepted on 2026-12-05 under the follow-up instruction. The conditions
below remain mandatory implementation and qualification work.

### ADR-0020 — Dynamic playlist definitions, lifecycle and management authority

Accepted 2026-12-05. Implementation conditions: freeze the exact endpoints/DTOs/error codes and
OpenAPI delta; define the additive migration (`managementScope=personal`,
`isActive=true`, `resultPolicy=null` for existing rows); test effective
`admin_catalog` authority and private-personal non-exposure; keep revision guards,
explicit set-active and audit fields; do not log raw MQL or imported documents.

### ADR-0021 — Bounded dynamic playlist evaluation sessions

Accepted 2026-12-05. Implementation conditions: specify tables, indexes and cleanup batches; test
session ownership, privacy-epoch invalidation, expiry, saturation, catalog
changes, concurrency and lock ordering; keep the legacy evaluation path for
definitions without a result policy; ensure no unbounded exact counts.

### ADR-0022 — Consent-based community rating membership in MQL

Accepted 2026-12-05. Implementation conditions: opt-in defaults to false; no administrator,
importer or playlist definition can opt an account in; no counts, rating values or
identifiers are exposed; consent and privacy-epoch updates are atomic; legacy
`anyRating` conversion requires an explicit warning and acknowledgement; consent
withdrawal invalidates affected sessions.

### ADR-0023 — Dynamic playlist definition interchange and evaluated snapshots

Accepted 2026-12-05. Implementation conditions: version the two formats; bound the parser and
document size; require server-owned preview/apply with receipts and idempotency;
keep source-mapping tombstones; never execute uploaded SQL or store the raw
document; re-vendor/regenerate all contract consumers together; preserve CLI
default export behavior.

## Verification of this review

- `python3 scripts/adr.py check` — passes.
- `python3 scripts/adr.py check --baseline-ref HEAD` — passes with the approval
  authorizations.
- `python3 -m unittest tests.test_adr` — passes.
- `python3 scripts/do-prechecks.py` — passes.

The eight approvals (ADR-0002, ADR-0005, ADR-0018, ADR-0019 and
ADR-0020–ADR-0023) are recorded in each ADR's metadata and lifecycle history, in
the single README index, and in
[`authorizations.json`](authorizations.json). The migration-time hashes in
`crosswalk.json` are intentionally not rewritten for these later changes; each
reviewed change is authorized separately in `authorizations.json`.
