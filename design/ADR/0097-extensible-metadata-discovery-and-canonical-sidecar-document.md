---
id: ADR-0097
title: "Extensible metadata discovery and the canonical sidecar document"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - cli
  - distribution
  - docs
categories:
  - ingestion
  - metadata
  - cli
  - architecture
summary: "One bounded parser and resolution framework feeds automatic ingestion and local diagnostics through a versioned document that cannot authorize filesystem work or operator overrides."
date_recorded: "2026-12-19"
date_proposed: "2026-12-19"
date_accepted: "2026-12-19"
date_rejected: null
date_superseded: null
decision_authority: "Melodee repository owner (direct instruction)"
decision_reference: "Owner direction in the 2026-12-19 implementation task: one shared framework for automatic normalization and CLI diagnostics; target application confirmed as Exact Audio Copy"
status_authority: "Melodee repository owner (direct instruction)"
status_reference: "Plan approval and direction in the 2026-12-19 session"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0085
  - ADR-0090
  - ADR-0094
related_adrs:
  - ADR-0018
  - ADR-0051
  - ADR-0067
  - ADR-0084
legacy_ids: []
qualification: "Parser, decoder, local diagnostics and normalized resolution are implemented and tested. Automatic ingestion stages the v2 document outside watched inputs, validates and reads it back, and constructs Release/Track decisions from it; technical CUE/source-identity and some compilation/credit classification remain adapter-owned. Disposable database ingestion suites pass. Support is limited to reviewed layouts; the website check was unavailable because the installed npm version conflicts with the declared engine range."
---

# ADR 0097 — Extensible metadata discovery and the canonical sidecar document

## 1. Context and problem statement

Sidecar parsing and field merging grew inside API source discovery while the CLI
could inspect metadata only through a running server. That prevents an operator
from diagnosing one unfamiliar file offline and makes every new application or
layout a change to ingestion orchestration. Parser selection, field confidence
and correction authority are also distinct concerns that were previously
implicit in merge order.

The CLI is an API client. Reading an explicitly named local file for a
diagnostic does not grant it catalog, database, storage-volume or ingestion
authority. The decision must make that boundary explicit.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Automatic ingestion must consume the normalized result without a CLI step. | Owner direction, 2026-12-19 | Shared resolution must be a library, not a command wrapper. |
| Single-file diagnosis must work with no server, database, audio or network. | Owner direction, 2026-12-19 | Parsing receives bounded content and optional read-only context. |
| A new layout must require only a parser, registration, fixtures and documentation. | Owner direction, 2026-12-19 | Orchestration and dispatch cannot contain format branches. |
| Generated metadata and ordinary sidecars cannot grant override authority. | Owner direction; ADR-0094 | Authority is assigned by the adapter from source role, never by content. |
| Documents cannot authorize cuts or establish source identity. | ADR-0090; ADR-0088 | Technical split validation stays in ingestion with verified audio. |
| Distribution and version boundaries remain independent. | ADR-0016 | The crate is an internal source dependency, not a new service or product version. |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| CLI calls an API parsing endpoint | One code copy | Requires server credentials and network; cannot diagnose an unfamiliar drop locally; expands the API contract | Rejected |
| Separate CLI parsers | No shared package change | Immediate drift in selection, limits and fields | Rejected |
| Runtime parser plugins | Additions without rebuild | Unreviewed code execution and an unbounded trust surface | Rejected |
| Shared crate with filesystem, network and database access | Convenient parsing | Pulls server infrastructure into diagnostics and makes parsers capable of side effects | Rejected |
| I/O-free shared engine with adapters and a non-authoritative document | Local and automatic use of the same logic; explicit trust boundary | Requires packaging the crate into both builds | Selected |

## 4. Decision

Provide one dependency-light Rust crate used by the API and CLI. It owns bounded
text decoding, parser descriptors and selection, format parsing, typed claims,
field resolution, the versioned metadata document, validation and execution
diagnostics. Format parsers are pure functions over supplied content and
optional read-only context.

The adapters own filesystem access, media probing, source identity and authority
assignment. The ingestion adapter consumes the typed resolved result and its
serialized staged representation. The `melodee` binary can run the same parsers,
inventory and resolver locally, but does not use them to ingest, resolve catalog
entities or access storage volumes.

`MetadataDocumentV2` is output for automatic ingestion and explicit preview. It
is not a control document. The reserved `melodee-metadata.json` remains the
operator correction path with its existing legacy and scoped v2 semantics. An
ordinary v2 document is never recursively ingested, and self-declared
`generatedBy`, parser IDs or provenance do not establish authority.

The descriptive decision and its precise owner direction are accepted. The
schema details, parser inventory and implementation mechanisms remain
implementation choices subject to the invariants below.

## 5. Rationale

The shared library removes behavior drift and permits a parser to be tested
without a running catalog. Keeping it I/O-free makes the difference between
diagnosis and ingestion structural rather than conventional. A document without
authority cannot redirect publication or cuts merely because a user copied it
into an inbound drop.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0097-C01 | Parsers MUST receive only bounded content and optional read-only context and MUST NOT perform filesystem, network or database operations. | Crate dependency and parser API review; parser tests |
| ADR-0097-C02 | Ingestion and single-file diagnostics MUST use the same registry, decoders, parsers and resolver. | Shared execution tests and parity tests |
| ADR-0097-C03 | Registry selection MUST depend on positive evidence, be independent of registration order, reject duplicate IDs and report ambiguity rather than choosing arbitrarily. | Registry tests |
| ADR-0097-C04 | Correction authority MUST come from the adapter's source role, never from a parser, ordinary document or serialized provenance. | Authority and legacy document tests |
| ADR-0097-C05 | Generated metadata MUST NOT authorize filesystem operations, cuts, source identity or overrides. | Ingestion safety and document tests |
| ADR-0097-C06 | A generated or ordinary v2 document MUST NOT be recursively consumed as a metadata source. | Document and discovery tests |
| ADR-0097-C07 | Parsing MUST be bounded, deterministic and free of lossy value fabrication. | Limit, decoding, fixture and fuzz tests |
| ADR-0097-C08 | Staging and review evidence MUST remain outside watched inputs and preserve receipts, watcher stability and operator files. | Ingestion lifecycle tests |
| ADR-0097-C09 | CLI local diagnostics MUST NOT require server configuration, credentials or network and MUST NOT ingest. | Process tests with clean home and unreachable server |
| ADR-0097-C10 | Inventory and verification formats MUST NOT invent descriptive fields. | Parser and resolver tests |
| ADR-0097-C11 | Version support MUST be claimed only from positive observed or specified evidence; an unsupported major cannot silently inherit a family parser. | Version dispatch and fixture tests |

## 7. Consequences and trade-offs

### Positive consequences

One parser and one field policy serve both entry points. Local diagnosis becomes
possible without expanding server reach. A parser can be added without editing
ingestion dispatch. The generated document explains decisions without becoming
a source of authority.

### Negative consequences and risks

Two build contexts and source archives must include the shared crate. A native
CLI now has a larger parser library and local filesystem code for diagnostics.
Directory inspection may lack the exact probe behavior of a configured server.
Reports therefore identify evidence gaps instead of claiming equivalence.

### Compatibility and product behavior

Existing operator files, retry, review, receipts, cleanup and catalog behavior
remain authoritative. Release-year handling keeps extraction dates out of release
years, and ambiguous track corrections must not attach to an arbitrary track.
Observable changes are recorded in the changelogs.

## 8. Security, privacy and data integrity

Inputs are untrusted. Reads are bounded and regular-file constrained; traversal,
symlink escape, remote references, external entities and executable expansion
are refused. Parser and report text is sanitized for terminal output. Persisted
provenance uses safe relative paths and source locations, not host paths or raw
bodies. Unresolved review evidence is bounded and retained outside inbound
storage. No new authorization path or secret is introduced.

## 9. Performance, memory and operational implications

Existing per-release limits are shared. Decoding happens once, audio is probed
once and resolution is linear in supplied claims. Documents and traces have
separate bounds. A recursive survey has aggregate budgets and reports exhaustion
rather than truncating silently. Parsing adds no service, daemon, cache or job.

## 10. Implementation, migration and recovery

Parsers move into the crate and their old production branches are removed as
their replacements land. Technical CUE planning remains in ingestion and uses
validated parsed structure plus verified audio. The API adapter supplies tags,
names and inventories; the CLI adapter supplies only local facts. The generated
document is staged outside watched inputs and is not a receipt input. Existing
operator files are read, never rewritten by discovery.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C02 | Locked crate tests and dependency inspection | No server infrastructure reachable; API and CLI share parser/decoder behavior | Passed — shared final resolution, staging readback and API/CLI tests |
| V02 | C03, C11 | Registry, version and synthetic-parser tests | Order-independent selection; honest unsupported results | Passed |
| V03 | C04, C05, C06 | Document authority and ingestion safety tests | No generated or ordinary document can authorize changes | Passed — parser/resolver authority tests plus API CUE, operator and staging round-trip/cleanup tests |
| V04 | C07 | Decoder, limit and arbitrary-byte tests | Bounded deterministic outcomes without fabricated values | Passed |
| V05 | C08 | Disposable ingestion lifecycle tests | Watcher, receipts, cleanup and operator edits remain valid | Passed with disposable database harness — 59 ingest, 7 auto-ingest and metadata-action tests |
| V06 | C09 | Native executable tests with clean environment | Local paths only; server flags rejected; no network | Passed |
| V07 | C10 | Inventory and quality parser tests | Zero invented descriptive fields; verification distinguished | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0085](0085-robust-release-year-discovery.md) | Separates extraction and verification dates from release years. |
| Refines | [ADR-0090](0090-ingestion-owned-cue-splitting-and-sidecar-metadata.md) | Keeps technical cuts ingestion-owned while sharing descriptive parsing. |
| Refines | [ADR-0094](0094-robust-inbound-source-processing.md) | Extends modular parsing to an offline consumer without changing operator authority. |
| Related | [ADR-0018](0018-ingestion-pipeline-as-built.md), [ADR-0067](0067-drop-janitor-signature-bound-processing-receipts.md) | Ingestion and staging remain separate from receipts and cleanup. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-19 | Accepted | Melodee repository owner | Direct task direction selecting the shared framework, automatic normalization and offline CLI diagnostics; clarified that the motivating application is Exact Audio Copy. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Unsampled format variants remain
unqualified until reviewed samples establish their layouts. The supplied fixture
collection labels design targets separately from measured behavior.
