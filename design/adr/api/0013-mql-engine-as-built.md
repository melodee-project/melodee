# ADR 0013 — MQL engine as built

**Status:** Proposed — as-built (reconstructed); owner review pending.
**Refines:** `design/DECISIONS.md` D21 (MQL underpins every Dynamic Playlist)
and D22 (portability); product contract in
[architecture 02](../../../api/design/architecture/02-query-and-playlists.md).

> This is an as-built reconstruction, not a new decision. It records the MQL
> engine implemented in the 1.1.0 candidate so future changes can be checked
> against it and drift is detectable. The governing decisions remain D21/D22
> and architecture 02; where rationale below is inferred rather than on
> record, it is marked.

## Context

MQL is a load-bearing, security-relevant component: dynamic playlists,
listener-state queries, history and portability all compile user input through
it into SQL. Its accepted direction is on record (D21/D22), but the concrete
grammar, bounds, registry and pagination contract existed only in code.
Provenance limitation: `src/mql/` entered this repository as a single
consolidated baseline commit (`6aec18c`, 2026-12-01); earlier development
history lives in the pre-consolidation repositories and is not available
here, so this record is reconstructed from the current code and its tests.

## Decision (as-built behaviour)

### Grammar and semantics (`mql/1`)

- Bounded typed boolean language over the canonical Track graph and the
  requesting account's listener state (`src/mql/mod.rs` module header).
- Precedence `not` > `and` > `or`; operators `=`, `!=`, `<`, `<=`, `>`, `>=`,
  `contains`, `starts_with`, `in`, `not in`, `is null`, `is not null`.
- SQL NULL semantics are preserved: only `is null` / `is not null` match
  missing values; identifiers are lower-case; keywords are case-insensitive.
- The engine is read-only over canonical state; it is not arbitrary
  aggregation SQL (architecture 02).

### Complexity bounds

Pinned constants in `src/mql/mod.rs`: 2,000 bytes of query, 100 AST nodes,
nesting depth 8, 100 list elements, 200 characters per string literal.
*Inferred:* the bounds keep parsing and compiled-SQL cost predictable per
request; the specific values are not on record as owner choices.

### Versioned field registry

`src/mql/parser.rs` defines `MQL_VERSION = "mql/1"` and a closed registry of
18 typed fields (`FIELDS`: track, release, artist, genre, quality, asset and
listener-state fields). The registry is authoritative for field spelling,
value kind and nullability; a field name outside the registry is rejected at
parse time. The unit test `registry_is_versioned_and_complete` in `parser.rs` keeps the
registry, the `Field` enum and the version string consistent. Adding a field
is a registry change and must be treated as a contract change (the field list
is exposed via `GET /api/v1/mql/fields`).

### Server-owned account injection and SQL compilation

The server parses, validates against the registry and compiles to
parameterized PostgreSQL (`src/mql/compile.rs`). The requesting account is
injected by the server, never by the query, so a query cannot read another
account's state. This is the security property behind D21 and must survive any
refactor.

### Pagination

Results page by an opaque keyset cursor over `(track.title_key, track id)`,
base64url-encoded and bounded on decode (512 characters); ordering is
deterministic (`src/mql/compile.rs`).

### Consumers

- HTTP endpoints `GET /api/v1/mql/fields`, `POST /api/v1/mql/validate`,
  `POST /api/v1/mql/execute` (`src/http/api/mql.rs`).
- Dynamic playlists persist pre-validated MQL and evaluate it at read time;
  they store no result snapshots (`src/store/playlists.rs` module header).
- Listener state export/import and history query MQL
  (`src/store/portability.rs`, `src/store/history.rs`).

## Evidence

- Source: `src/mql/{mod,parser,compile}.rs`, `src/http/api/mql.rs`,
  `src/store/playlists.rs`, `src/store/history.rs`,
  `src/store/portability.rs`.
- Tests: unit tests in `parser.rs` (6) and `compile.rs` (8);
  `suite:api_v1` (93 tests) and `suite:database` (87 tests) as run by the API
  gate on 2026-12-04.
- Design: `design/DECISIONS.md` D21/D22,
  `design/architecture/02-query-and-playlists.md`.
- Commit: `6aec18c` (consolidated baseline, 2026-12-01) — sole in-repo
  history for `src/mql/`.

## Drift checks

A change to the grammar, the bounds, the registry size or field spellings, the
account-injection property, the compile-to-parameterized-SQL property or the
cursor contract must update this record in the same change, or be explicitly
rejected against it.
