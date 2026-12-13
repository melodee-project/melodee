---
id: ADR-0019
title: "MQL engine as built"
status: Accepted
record_kind: as-built
scope: component
components:
  - api
categories:
  - query
  - as-built
  - security
  - drift-control
summary: "As-built reconstruction of the MQL grammar, bounds, field registry, account injection, SQL compilation, pagination and consumers."
date_recorded: "2026-12-04"
date_proposed: "2026-12-04"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in session on 2026-12-05: review all non-accepted ADRs and approve those with low or no risk."
status_authority: "Project owner"
status_reference: "Owner instruction in session on 2026-12-05: review all non-accepted ADRs and approve those with low or no risk."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
related_adrs:
  - ADR-0011
  - ADR-0021
legacy_ids:
  - "api/0013"
  - "design/adr/api/0013-mql-engine-as-built.md"
qualification: "Accepted on 2026-12-05 as an accurate as-built description after verification of the cited source, tests and commits. Acceptance confirms the description, not inferred owner intent or production qualification; inferred rationale remains labelled and future changes still require an ADR."
---

# ADR 0019 — MQL engine as built

> **As-built reconstruction.** This is not a new decision. It records the MQL
> engine implemented in the 1.1.0 candidate so future changes can be checked
> against it and drift is detectable. The governing decisions remain
> [ADR-0011](0011-query-and-user-state.md) (MQL underpins every Dynamic Playlist)
> and its portability provision; the detailed product contract is
> [api/design/architecture/02-query-and-playlists.md](../../api/design/architecture/02-query-and-playlists.md).
> Where rationale below is inferred rather than on record, it is marked.

## 1. Context and problem statement

MQL is a load-bearing, security-relevant component: dynamic playlists,
listener-state queries, history and portability all compile user input through it
into SQL. Its accepted direction is on record (D21/D22, now
[ADR-0011](0011-query-and-user-state.md)), but the concrete grammar, bounds,
registry and pagination contract existed only in code.

Provenance limitation: `api/src/mql/` entered this repository as a single
consolidated baseline commit (`6aec18c`, 2026-12-01); earlier development history
lives in the pre-consolidation repositories and is not available here, so this
record is reconstructed from the current code and its tests.

The problem is drift detection over a component whose details are security
relevant. An undocumented change to the account-injection property, the field
registry or the cursor contract would be invisible to review. This record makes
the implemented contract explicit without asserting owner intent.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| MQL underpins every Dynamic Playlist and portability queries | [ADR-0011](0011-query-and-user-state.md) (D21/D22) | The engine is a shared server capability, not a per-feature parser |
| Query input must be typed and bounded | Recorded decision in this ADR; [ADR-0011](0011-query-and-user-state.md) | Grammar, AST, nesting and literal bounds are recorded |
| A query must never read another account's state | Recorded security property in this ADR (D21) | The requesting account is injected by the server, never by the query |
| Evaluation is read-only over canonical state | Recorded decision in this ADR; architecture 02 | The engine is not arbitrary aggregation SQL |
| Field spelling and types must be authoritative | Recorded decision in this ADR | A closed, versioned registry rejects unknown fields at parse time |
| Results must page deterministically | Recorded decision in this ADR | An opaque keyset cursor over `(track.title_key, track id)` is used |
| Adding a field is a contract change | Recorded decision in this ADR; [ADR-0016](0016-ecosystem-versioning.md) | Registry changes require contract review and re-vendoring |
| Consumers must share one engine | Recorded consumers in this ADR | HTTP endpoints, dynamic playlists, history and portability all use it |

## 3. Alternatives considered

An as-built record documents one implemented design; it does not re-select among
alternatives. The table records the implemented option and the observable
alternatives that the source record's stated properties exclude.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Bounded typed boolean language compiled to parameterized SQL | Typed field validation, predictable cost, injection-safe compilation | Requires a registry and parser maintenance | Implemented and recorded (observed, not a new selection) |
| Accept arbitrary SQL or general aggregation expressions | Maximum expressiveness | Unbounded cost and a much larger injection surface; not read-only over canonical state | Excluded by the recorded read-only, non-aggregation property |
| Let a query name its account, or accept an account parameter from the caller | Simpler evaluation plumbing | A query could read another account's state, defeating the core security property | Excluded; the server injects the requesting account |
| Resolve field names dynamically without a closed registry | Easier field additions | Unknown or misspelled fields would silently change meaning; no authoritative spelling | Excluded; unknown fields are rejected at parse time |
| Offset pagination instead of a keyset cursor | Simpler paging contract | Unstable ordering under concurrent changes and unbounded offsets | Excluded; an opaque bounded keyset cursor is implemented |

## 4. Decision

This section records as-built behavior only. It is not an owner decision and
confers no authorization.

### Grammar and semantics (`mql/1`)

- Bounded typed boolean language over the canonical Track graph and the requesting
  account's listener state (`api/src/mql/mod.rs` module header).
- Precedence `not` > `and` > `or`; operators `=`, `!=`, `<`, `<=`, `>`, `>=`,
  `contains`, `starts_with`, `in`, `not in`, `is null`, `is not null`.
- SQL NULL semantics are preserved: only `is null` / `is not null` match missing
  values; identifiers are lower-case; keywords are case-insensitive.
- The engine is read-only over canonical state; it is not arbitrary aggregation
  SQL (architecture 02).

### Complexity bounds

Pinned constants in `api/src/mql/mod.rs`: 2,000 bytes of query, 100 AST nodes,
nesting depth 8, 100 list elements, 200 characters per string literal.

*Inferred:* the bounds keep parsing and compiled-SQL cost predictable per request;
the specific values are not on record as owner choices.

### Versioned field registry

`api/src/mql/parser.rs` defines `MQL_VERSION = "mql/1"` and a closed registry of
18 typed fields (`FIELDS`: track, release, artist, genre, quality, asset and
listener-state fields). The registry is authoritative for field spelling, value
kind and nullability; a field name outside the registry is rejected at parse time.
The unit test `registry_is_versioned_and_complete` in `parser.rs` keeps the
registry, the `Field` enum and the version string consistent. Adding a field is a
registry change and must be treated as a contract change (the field list is
exposed via `GET /api/v1/mql/fields`).

### Server-owned account injection and SQL compilation

The server parses, validates against the registry and compiles to parameterized
PostgreSQL (`api/src/mql/compile.rs`). The requesting account is injected by the
server, never by the query, so a query cannot read another account's state. This is
the security property behind D21 and must survive any refactor.

### Pagination

Results page by an opaque keyset cursor over `(track.title_key, track id)`,
base64url-encoded and bounded on decode (512 characters); ordering is
deterministic (`api/src/mql/compile.rs`).

### Consumers

- HTTP endpoints `GET /api/v1/mql/fields`, `POST /api/v1/mql/validate`,
  `POST /api/v1/mql/execute` (`api/src/http/api/mql.rs`).
- Dynamic playlists persist pre-validated MQL and evaluate it at read time; they
  store no result snapshots (`api/src/store/playlists.rs` module header).
- Listener state export/import and history query MQL
  (`api/src/store/portability.rs`, `api/src/store/history.rs`).

## 5. Rationale

Recorded rationale, from the governing decision: the accepted direction requires
that every Dynamic Playlist be based on server-validated MQL, that private query
fields be evaluated for the requesting user, and that state and statistics use
canonical identities. The implemented engine is the concrete mechanism for those
requirements.

Inferred from the recorded implementation evidence: a closed registry rejects
unknown fields at parse time so a query cannot silently change meaning; compiling
against a validated registry makes the parameterized SQL predictable; server-side
account injection is what turns "private fields" into an enforceable property
rather than a convention; and a bounded keyset cursor keeps paging deterministic
without unbounded offsets.

Explicitly labelled inference from the source record: *the bounds keep parsing and
compiled-SQL cost predictable per request; the specific values are not on record as
owner choices.*

## 6. Binding architectural constraints and invariants

These are recorded as-built invariants for drift detection. They are proposed, not
binding, until the owner confirms this reconstruction.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0019-C01 | MQL MUST remain a bounded typed boolean language over the canonical Track graph and the requesting account's listener state, with precedence `not` > `and` > `or` and the recorded operator set. | V01 |
| ADR-0019-C02 | SQL NULL semantics MUST be preserved: only `is null` / `is not null` match missing values; identifiers are lower-case and keywords case-insensitive. | V01 |
| ADR-0019-C03 | The engine MUST remain read-only over canonical state and MUST NOT become arbitrary aggregation SQL. | V02 |
| ADR-0019-C04 | The engine MUST enforce the pinned bounds: 2,000 bytes of query, 100 AST nodes, depth 8, 100 list elements and 200 characters per string literal. | V03 |
| ADR-0019-C05 | The field registry MUST remain the closed, versioned `mql/1` registry of 18 typed fields and MUST be authoritative for spelling, value kind and nullability; an unknown field MUST be rejected at parse time. | V04 |
| ADR-0019-C06 | The unit test `registry_is_versioned_and_complete` MUST keep the registry, the `Field` enum and `MQL_VERSION` consistent. | V04 |
| ADR-0019-C07 | Adding a field MUST be treated as a registry and contract change, including the `GET /api/v1/mql/fields` surface. | V05 |
| ADR-0019-C08 | The requesting account MUST be injected by the server, never by the query; a query MUST NOT be able to read another account's state. | V06 |
| ADR-0019-C09 | Compilation MUST produce parameterized PostgreSQL that validates against the registry. | V06 |
| ADR-0019-C10 | Pagination MUST use an opaque base64url keyset cursor over `(track.title_key, track id)`, bounded on decode at 512 characters, with deterministic ordering. | V07 |
| ADR-0019-C11 | Dynamic playlists MUST persist pre-validated MQL and evaluate at read time without storing result snapshots; portability and history MUST query through the same engine. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Query input is typed, bounded and validated against an authoritative registry, so
  misspellings and unsupported constructs fail fast.
- Server-side account injection makes the private-state boundary enforceable.
- One engine serves HTTP, dynamic playlists, history and portability, so behavior
  cannot diverge per feature.
- Deterministic keyset paging avoids duplicate or skipped results under concurrent
  catalog changes.

### Negative consequences and risks

- The registry is closed, so every new queryable field is a contract change rather
  than a schema-only addition.
- Pinned numeric bounds can reject a legitimate but very large query, and they are
  not recorded as owner choices.
- The engine is not a general aggregation language, so reporting and analytical
  questions cannot be expressed through MQL.
- Provenance is limited to the consolidated baseline commit; earlier design
  discussion is not available in this repository.
- Client-side field lists must be kept in step with the registry or they will
  offer fields the server rejects.

### Compatibility and product behavior

This record does not change product behavior; it describes it. It is Accepted
(2026-12-05), so it does not authorize changes and does not supersede
[ADR-0011](0011-query-and-user-state.md). Changing the grammar, bounds, registry or
cursor contract would be a contract change under
[ADR-0016](0016-ecosystem-versioning.md). The evaluation model proposed in
[ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) would reuse this engine
through a shared service; it is Accepted (2026-12-05) and does not alter the
recorded engine.

## 8. Security, privacy and data integrity

The central property is recorded explicitly: the requesting account is injected by
the server, never by the query, so a query cannot read another account's state.
Compilation produces parameterized SQL against a validated registry, which prevents
query text from becoming SQL structure. The language is read-only, so a query
cannot mutate canonical state. Bounds limit parsing and compilation cost. Unknown
fields are rejected at parse time, which prevents silent semantic drift. The
cursor is opaque, base64url-encoded and bounded on decode, so a client cannot use
it to inject structure. These properties are recorded as security invariants that
must survive any refactor.

## 9. Performance, memory and operational implications

Recorded bounds: 2,000 bytes of query, 100 AST nodes, nesting depth 8, 100 list
elements, 200 characters per string literal, and a 512-character cursor bound.
The inferred purpose of the bounds is predictable per-request parsing and
compiled-SQL cost; the specific values are not on record as owner choices. No
latency, throughput or memory measurement is recorded in this source record, and
the suite counts below describe test volume, not performance. Dynamic playlists
evaluate at read time and store no result snapshots, which is a storage decision
with a query-time cost.

## 10. Implementation, migration and recovery

The source record is the implementation map: `api/src/mql/{mod,parser,compile}.rs`,
`api/src/http/api/mql.rs`, `api/src/store/playlists.rs`,
`api/src/store/history.rs` and `api/src/store/portability.rs`. Recovery is not
applicable in the transactional sense: the engine is read-only over canonical
state, so a failed evaluation leaves no partial state behind.

Drift checks: a change to the grammar, the bounds, the registry size or field
spellings, the account-injection property, the compile-to-parameterized-SQL
property or the cursor contract must update this record in the same change, or be
explicitly rejected against it.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0019-C01, C02 | Parser and compiler unit tests over precedence, operators and NULL semantics | Recorded precedence and operator behavior; only `is null` / `is not null` match missing values | Recorded — parser unit tests (6) and compile unit tests (8) listed as run by the API gate on 2026-12-04; per-test results not stated |
| V02 | ADR-0019-C03 | Code review of the compile surface and negative tests | No mutation or general aggregation path; read-only over canonical state | Recorded as a property in the source record; no dedicated test named |
| V03 | ADR-0019-C04 | Query fixtures at and beyond each bound | Oversized query, AST, depth, list and literal inputs are rejected | Recorded as pinned constants; no dedicated test named |
| V04 | ADR-0019-C05, C06 | `registry_is_versioned_and_complete` and unknown-field parse attempts | Registry, `Field` enum and `MQL_VERSION` agree; unknown fields are rejected | Recorded — unit test named in `parser.rs` |
| V05 | ADR-0019-C07 | Registry change review plus `GET /api/v1/mql/fields` and contract diff | A new field is treated as a contract change and appears in the published field list | Planned; contract re-vendoring under ADR-0016 |
| V06 | ADR-0019-C08, C09 | Two accounts querying the same MQL; inspect compiled SQL | Each account sees only its own state; SQL is parameterized | Recorded — `suite:api_v1` (93 tests) and `suite:database` (87 tests) listed as run on 2026-12-04 |
| V07 | ADR-0019-C10 | Cursor round-trip, tampered and oversized cursors | Ordering is deterministic; oversized or invalid cursors are rejected | Recorded as implemented in `compile.rs`; `suite:api_v1` listed as run |
| V08 | ADR-0019-C11 | Playlist, history and portability evaluation review | Persisted MQL is re-evaluated at read time with no result snapshots stored | Recorded via the consumer module headers; suites listed as run on 2026-12-04 |

The source record lists `suite:api_v1` (93 tests) and `suite:database` (87 tests)
as run by the API gate on 2026-12-04 and names the parser/compile unit tests; it
does not state per-suite pass results, so this reconstruction reports them as
recorded evidence rather than as a fresh pass.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Records how the accepted MQL and portability decision is implemented |
| Related | [ADR-0011](0011-query-and-user-state.md) | Governing accepted decision for MQL as the basis of dynamic playlists |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Proposed bounded evaluation sessions would consume this engine through a shared service |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Registry additions are contract changes under the versioning rules |
| Requirement | [api/design/architecture/02-query-and-playlists.md](../../api/design/architecture/02-query-and-playlists.md) | Detailed product contract for query and playlists |
| Requirement | [api/design/DECISIONS.md](../../api/design/DECISIONS.md) | Decision register D21/D22 cited by the source record |
| Evidence | `api/src/mql/{mod,parser,compile}.rs` | Engine source named by the record |
| Evidence | `api/src/http/api/mql.rs`, `api/src/store/playlists.rs`, `api/src/store/history.rs`, `api/src/store/portability.rs` | Consumers named by the record |
| Evidence | Unit tests in `parser.rs` (6) and `compile.rs` (8); `suite:api_v1` (93), `suite:database` (87) | Tests listed as run by the API gate on 2026-12-04 |
| Evidence | Commit `6aec18c` (consolidated baseline, 2026-12-01) | Sole in-repository history for `api/src/mql/` |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-04 | Proposed as an as-built reconstruction | Repository authoring during the MQL consolidation review | Written to pin implemented engine behavior; owner confirmation was pending at the time |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, Proposed status preserved at migration |
| 2026-12-05 | Accepted as an accurate as-built description | Project owner | Owner instruction to review non-accepted ADRs and approve low/no-risk records; source, tests and cited commits verified |

This record was Accepted on 2026-12-05 as an accurate as-built description after
the cited source, tests and commits were verified. Acceptance confirms the
description of implemented behavior; it does not confirm that inferred rationale was
the owner's original intent, does not authorize new architecture and does not
establish production qualification.

## 14. As-built reconstruction and outstanding decisions

This **is** an as-built reconstruction. Implementation evidence relied on:

- Source: `api/src/mql/{mod,parser,compile}.rs`, `api/src/http/api/mql.rs`,
  `api/src/store/playlists.rs`, `api/src/store/history.rs`,
  `api/src/store/portability.rs`.
- Tests: unit tests in `parser.rs` (6) and `compile.rs` (8); `suite:api_v1`
  (93 tests) and `suite:database` (87 tests) as run by the API gate on 2026-12-04.
- Design: `api/design/DECISIONS.md` D21/D22 and
  `api/design/architecture/02-query-and-playlists.md`.
- Commit: `6aec18c` (consolidated baseline, 2026-12-01) — sole in-repository
  history for `api/src/mql/`.

Provenance limitation: earlier development history for `api/src/mql/` lives in the
pre-consolidation repositories and is not available here, so this record is
reconstructed from the current code and tests only. Inferred rationale is labelled
in sections 4 and 5, and the specific bound values are recorded as implementation
bounds rather than owner choices.

The description is accepted; the following remain future-change questions, not
blockers to this description:

- Changing the grammar, bounds, registry size or field spellings requires a new
  or amended Accepted ADR.
- The pinned numeric bounds are implementation bounds, not owner-selected
  permanent limits.
- The field registry remains closed; adding a field is a contract change that
  requires a versioning decision.

Conflicts with approved requirements or Accepted ADRs discovered later must be
reported as discrepancies against [ADR-0011](0011-query-and-user-state.md), not
resolved by editing this reconstruction or by treating implemented behavior as
approval.
