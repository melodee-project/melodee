---
id: ADR-0099
title: "Administrative File Inspector for bounded sidecar inspection"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - api
  - admin-ui
  - ingestion
  - diagnostics
  - security
summary: "An administrator may upload one bounded sidecar for a transient, read-only parse by the authoritative ingest parsers; the report is returned without storage, logging, or catalog effect."
date_recorded: "2026-12-19"
date_proposed: "2026-12-19"
date_accepted: "2026-12-19"
date_rejected: null
date_superseded: null
decision_authority: "Melodee repository owner (plan approval)"
decision_reference: "Owner approval of the 2026-12-19 plan for an Admin UI File Inspector that parses a dropped sidecar through the API"
status_authority: "Melodee repository owner (plan approval)"
status_reference: "Plan approval in the 2026-12-19 session"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0002
  - ADR-0008
  - ADR-0016
  - ADR-0093
  - ADR-0094
  - ADR-0097
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-19 with the implementation plan. The API prechecks pass (including the security suite), and the Admin UI typecheck, component tests and production build pass locally; a disposable-stack browser check and production qualification remain separate."
---

# ADR 0099 — Administrative File Inspector for bounded sidecar inspection

## 1. Context and problem statement

Melodee already has bounded parsers for the sidecars it uses during inbound discovery: CUE, NFO, M3U/M3U8, SFV, LOG, TXT and JSON, including the reserved `melodee-metadata.json` operator override. Operators currently have no way to ask how one supplied file will be read without placing it in an inbound volume and running ingestion.

A second parser in the browser would inevitably disagree with the ingest parser. Asking the API to inspect a server filesystem path would instead widen the page's authority and would not help an administrator holding a file on their own computer. A diagnostic surface therefore needs to accept file content as input while remaining outside the catalog, storage and job model.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The API is authoritative for parsing and storage; browser applications never read storage directly | [AGENTS.md](../../AGENTS.md), ADR-0008 | The browser sends the file to an API operation; it does not read inbound volumes or maintain a second parser |
| Sidecar parsing is bounded and shared with ingestion | ADR-0094, ADR-0097, [`source.rs`](../../api/src/ingest/source.rs) | Inspection uses the same decoders and parsers rather than a separate implementation |
| New API surface is additive under `/api/v1` | ADR-0016 | Two administrative operations are added without changing existing operations or stored data |
| Bounded operator diagnostics are read-only | ADR-0093 | The report explains the file but offers no apply, retry or reconciliation action |
| Administrative access remains server-authorized | ADR-0002, ADR-0008 | The API checks `admin_storage` and normal session/CSRF handling; the UI capability check is not authorization |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Parse the file in the browser | No upload; immediate response | Duplicates seven parsers and their future changes; browser output would not reliably match ingestion | Rejected |
| Inspect a server-side path | Reuses the server parser and storage browsing | Requires filesystem authority for a local diagnostic; operators cannot inspect a file held only on their computer; path access would create a new security surface | Rejected |
| Store the upload, then parse it as a job | Reuses existing job infrastructure | Adds retained potentially sensitive content, cleanup, authorization and job lifecycle requirements for a read-only diagnostic | Rejected |
| Send one bounded file to the API for an in-memory parse | One parser authority; works with a local file; no storage or job state | File content crosses a new request boundary and must be tightly bounded and non-retained | Selected |

## 4. Decision

The Admin UI provides a File Inspector page. An administrator drags or selects one local sidecar, and the browser sends its bytes in one multipart request to an authenticated API operation. The API identifies the sidecar from the validated basename, runs the same bounded decoding and parser path used by inbound discovery, and returns one versioned report containing file statistics, parser identity, an outcome, recognised fields or tables, diagnostics and plain explanatory notes.

The first report surface covers CUE, NFO, M3U/M3U8, SFV, LOG, TXT and JSON. The reserved `melodee-metadata.json` filename is identified separately from ordinary JSON evidence. Audio, artwork, LRC, archives and directories are not inspected.

Inspection is read-only and transient. The API does not write the content to a database, storage volume, temporary file, job or audit log, and does not use it to change a Release. The browser does not retain the content or report in local storage, IndexedDB, analytics or the URL. Response caching is disabled. The report states that it describes this file alone and does not verify referenced files or determine merged metadata.

The operation requires the existing `admin_storage` capability. The UI describes the parser, format, limits and result but performs no catalog operation. It may not use a file's content as executable markup.

## 5. Rationale

The value of inspecting a sidecar is knowing what Melodee's own parser accepts. Reusing the server parser is therefore not an optimization but the product requirement; a client parser would produce confident wrong answers whenever the two implementations differ. Sending the file to a non-retaining operation keeps the browser a pure API consumer without creating a stored-object lifecycle. A separate path-inspection operation would add a more consequential filesystem authority than a bounded parse of content the operator already chose to supply.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0099-C01 | Inspection MUST use the same decoding and sidecar parsers as inbound discovery; it MUST NOT introduce a second parser or accept content those parsers reject | V01 |
| ADR-0099-C02 | The API MUST parse in request memory and MUST NOT persist, enqueue, log as content, or apply the file or report | V02 |
| ADR-0099-C03 | The operations MUST require server-side administrative capability and normal session/CSRF protection; the file MUST be sent in the request body with a validated basename, not in a URL | V03 |
| ADR-0099-C04 | Input MUST be limited to 256 KiB and report tables/diagnostics MUST be bounded; parsing MUST NOT open paths, resolve references, verify files or fetch URLs | V04 |
| ADR-0099-C05 | Malformed supported content MUST return a report with diagnostics and an unparsed or warning-bearing outcome, not an HTTP failure; unsupported or oversized input MUST fail explicitly | V05 |
| ADR-0099-C06 | The UI MUST provide a keyboard path, must not persist or cache file content, and MUST render report values only as text | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- Operators can diagnose a sidecar without preparing an ingest or changing a Release.
- The report can show the exact parser outcome and diagnostics, including why content was rejected.
- No new storage, database migration, job kind or background retention requirement is introduced.

### Negative consequences and risks

- File content necessarily leaves the browser for the API. Administrators are told this before selecting a file; the operation does not retain it.
- A new authenticated upload surface exists. It is limited to one small part, one capability, bounded parsing and no side effects.
- Report labels are part of a presentation-oriented API response. They are bounded, stable values, not a substitute for UI localization or a general export format.

### Compatibility and product behavior

The two operations are additive content under `/api/v1`; no existing operation, stored record or client behavior changes. The CLI gains no command. The UI gains one route and navigation entry. There is no migration or upgrade step.

## 8. Security, privacy and data integrity

The session and CSRF boundary is unchanged. The API checks `admin_storage` before polling the untrusted multipart body. Exactly one `file` part is accepted; its filename must be a safe basename, extra parts are refused, and the byte bound is enforced while streaming. The parser receives bytes only, has no filesystem or network authority, and cannot verify a checksum, resolve a playlist entry or execute markup. Diagnostics and parsed values are displayed as text. The API sets `Cache-Control: no-store`; the browser transport already disables caching and credentials are same-origin.

The non-retention promise is an architectural constraint, not a claim that TLS terminates invisibly: the content traverses the same-origin HTTPS request path and may exist in request memory while being parsed. No content is included in diagnostics or access logs by the implementation.

## 9. Performance, memory and operational implications

One request holds at most 256 KiB of content plus bounded parser structures and a display-bounded report. Work is proportional to the file size and the existing parser limits, and no new concurrency, queue or rate-limit subsystem is introduced. Report tables show at most 200 rows and at most 100 diagnostics by default, preserving totals for omitted rows. Operators see the same limits from the API before selecting a file.

## 10. Implementation, migration and recovery

The API adds a read-only descriptor and a multipart parse operation under `/api/v1/admin/ingest/sidecar-inspector`, backed by an inspection service that calls the existing `ingest::source` parsers and the shared metadata decoder. The Admin UI adds the page, route and navigation entry, a multipart transport helper and generated contract types. No schema or configuration migration exists; removing the page and operations restores the previous product without data recovery.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0099-C01 | `cargo test -p melodee-api --lib`, including inspection tests through the ingest parser wrappers | The same parsers accept/reject the fixture, and report counts match accepted fields | Passed (API library tests) |
| V02 | ADR-0099-C02 | Handler and service review; the service has no database/storage/job dependency and the handler only checks capability | No database, storage, job or audit write and no content logging | Passed (code review; no end-to-end side-effect test run) |
| V03 | ADR-0099-C03 | `sidecar_inspector_routing_tests`, the inventory contract test, and the API security suite | Missing capability is denied; automation is excluded; CSRF follows existing mutation middleware; filename is not in a URL | Passed (policy, inventory, and API security suite) |
| V04 | ADR-0099-C04 | Inspection and multipart handler unit tests for the byte limit and table truncation; parser review | Limit enforced before parsing; report bounded; no path or network resolution | Passed (unit tests) |
| V05 | ADR-0099-C05 | Parser tests for malformed content, handler tests for framing and size, and classification tests | Supported malformed content returns a report; unsupported is 415 and oversized is 413 | Partially verified (unit-level outcomes; no end-to-end HTTP test run) |
| V06 | ADR-0099-C06 | `FileInspectorPage.test.tsx` (8 tests) and source review of storage/HTML use | Drop and picker work; status announced; no browser persistence or HTML injection | Passed (component tests); disposable-stack browser check pending |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0002](0002-origin-and-storage.md) | Same-origin and storage boundaries remain unchanged |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Browser applications remain API consumers |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive contract changes retain the v1 major |
| Related | [ADR-0093](0093-inbound-review-and-ingest-diagnostics.md) | Read-only diagnostics pattern for operators |
| Related | [ADR-0094](0094-robust-inbound-source-processing.md) | Sidecar evidence and operator metadata override behavior |
| Related | [ADR-0097](0097-extensible-metadata-discovery-and-canonical-sidecar-document.md) | Shared parser framework used for the report |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-19 | Proposed | Implementation planning | Plan for an Admin UI File Inspector accepting one dropped sidecar and displaying parsing, statistics and information |
| 2026-12-19 | Accepted | Melodee repository owner | Approval of the plan, including the ephemeral server-side parsing decision and non-retention requirements |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The decision was proposed and accepted before implementation. Outstanding work is limited to completing the implementation and replacing Planned verification states with executed evidence; any later change to the trust, parsing or retention boundary requires a new or amended decision.
