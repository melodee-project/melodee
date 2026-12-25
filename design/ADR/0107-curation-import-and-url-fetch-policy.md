---
id: ADR-0107
title: "Curation import and bounded public HTTPS fetch policy"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - cli
  - distribution
categories:
  - import
  - network
  - security
  - storage
  - dependencies
summary: "Public HTTPS Curation fetching and import use env-only limits, hop-revalidated DNS-pinned requests, pure-Rust static parsers, immutable drafts and review-first trust."
date_recorded: "2026-12-24"
date_proposed: "2026-12-24"
date_accepted: "2026-12-24"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction in the 2026-12-24 session authorizing Stage S1 of design/curations/AGENT-IMPLEMENTATION-PLAN.md after approving the ratified design/curations/ architecture at commit ab832af."
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-24 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0073
  - ADR-0096
  - ADR-0103
related_adrs:
  - ADR-0008
  - ADR-0099
  - ADR-0100
  - ADR-0104
  - ADR-0106
legacy_ids: []
qualification: "Accepted 2026-12-24. Implementation and qualification are tracked by stages S2, S4 and S9; tests use local mocks and structural analogues rather than live publishers."
---

# ADR 0107 — Curation import and bounded public HTTPS fetch policy

## 1. Context and problem statement

A Curation may begin with a pasted URL, clipboard text, a file or manual entry.
The API must fetch and parse public documents without becoming a general-purpose
network proxy, and it must never treat a blocked, truncated or script-dependent
page as a valid empty list. Source pages also vary in structure and pagination:
a ranked editorial list, a chronological selection with tier markers and a
multi-page aggregate need different extraction decisions.

The existing artwork fetch policy (ADR-0096, refined by ADR-0103) establishes
public HTTPS, optional host allowlists, DNS validation, pinned sockets and
hop-by-hop redirect revalidation. Curation document fetching is a distinct policy
because it parses untrusted documents and may follow pagination. It must reuse
the security model without treating artwork authorization as authority for
arbitrary document access.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| URL, clipboard and local-file imports must preview before publication | [PRD](../../design/curations/PRD.md), [IMPORT](../../design/curations/IMPORT.md) | Parse into bounded UTF-8 draft rows with evidence and diagnostics |
| Public HTTPS fetching must be bounded and revalidate every hop | ADR-0096, ADR-0103, [OPERATIONS](../../design/curations/OPERATIONS.md) | Dedicated fetcher with public-IP DNS and pinned sockets |
| Network limits and allowlists are environment-owned | ADR-0073, [OPERATIONS](../../design/curations/OPERATIONS.md) | `MELODEE_CURATION_FETCH_*` is read-only through the API |
| Parsing must not execute scripts, macros or remote resources | [IMPORT](../../design/curations/IMPORT.md), [OPERATIONS](../../design/curations/OPERATIONS.md) | Pure static parsers and no spreadsheet formula evaluation |
| Import must not store document bodies in PostgreSQL | ADR-0008, [SPEC](../../design/curations/SPEC.md) | Drafts contain text facts; optional raw captures use managed storage |
| Scheduled trust is opt-in and review-first | [IMPORT](../../design/curations/IMPORT.md) | Schedules and `trusted_refresh` default off |
| The two compatibility targets must remain offline-testable | [IMPORT](../../design/curations/IMPORT.md) | Local structural analogues and injected transport |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Browser-side or headless-browser fetching | Reuses a browser | Bypasses server authorization, creates ambient credentials and adds a runtime | Rejected |
| Reuse the artwork image fetcher unchanged | Existing SSRF controls | Image policy lacks document parsing, pagination and text limits | Rejected |
| A generic HTTP proxy with caller headers | Flexible for operators | Credential forwarding, SSRF and unbounded response risk | Rejected |
| Dedicated static document fetcher plus typed parsers and review drafts | Bounded and auditable | More explicit parser/profile code | Selected |
| Execute spreadsheet formulas or external links to obtain values | Convenient import | Code execution and remote-resource risk | Prohibited |

## 4. Decision

1. **Configuration is environment-only.** `MELODEE_CURATION_FETCH_*` controls the
   global kill switch, optional host allowlist, per-page and total byte limits,
   page count, redirect count, request/run timeouts and per-origin concurrency.
   The effective values are exposed read-only through existing configuration
   projection. No API, UI, source record or imported document can change them.
2. **The fetch policy is distinct from artwork policy.** Public HTTPS is enabled
   by default with no URL credentials. Every request and every redirect or
   pagination hop resolves and validates public addresses, rejects mixed or
   non-public DNS answers, pins the validated address while preserving host and TLS
   verification, and rejects non-approved ports and ambiguous address forms. No
   cookies, bearer tokens, local files, ambient credentials or arbitrary caller
   headers are forwarded. Redirects are manual and revalidated.
3. **Bounds fail closed.** Core permits one document and at most five redirects;
   Extended permits at most 20 pages, five redirects per fetch and 30 MiB decoded
   total. The configured defaults include five MiB per page, 20,000 entries, 20
   seconds per request, a three-minute run budget and two requests per origin.
   Type mismatches, decompression/expansion bombs, over-limit streams, timeouts and
   blocked pages are errors, never successful empty imports.
4. **Extraction is static and evidence-preserving.** Matching declarative source
   templates and profiles are tried before generic table/list/repeated-block/text
   extraction. The implementation uses vetted pure-Rust parsing crates for
   CSV/TSV, static HTML, Markdown and XLSX; no JavaScript runtime or headless
   browser is introduced. Source rows retain printed text, positions, ranks,
   tiers and evidence. Navigation and promotional noise is excluded without
   inventing identities or ranks. Formulas, macros and external links are never
   executed; spreadsheet cells containing them are diagnosed and cannot silently
   enter an edition.
5. **Pagination is explicit.** Extended collection follows authorised next links
   or source patterns, preserves one global sequence, detects loops, duplicates,
   overlaps, missing pages and count mismatches, and presents a partial result
   for review. A partial edition is labelled, has documented scope and excluded
   rows, is not scored by default and never claims completion from an incomplete
   fetch.
6. **Publication is reviewed.** Preview returns immutable draft evidence,
   diagnostics, candidate matches and a revision/digest. Apply requires authority
   for that reviewed draft, checks the source and edition revisions, and switches
   one coherent active edition. Identical content records a check without new
   membership. A failed or cancelled import leaves the prior active edition.
7. **Refresh trust is opt-in.** Scheduled checks are inactive until configured.
   Conditional reads use `ETag`/`Last-Modified`; per-host budgets, backoff, pause,
   cancellation and error categories are visible. `trusted_refresh` defaults off
   and applies only within strict size, format, ranking-semantics, conflict and
   delta limits. Any breach returns to review. A qualifying change produces one
   deduplicated notification linked to its diff. Page bodies are discarded by
   default; optional raw captures require explicit enablement, bounds and managed
   storage, never database binary data.
8. **Portable exchange is not authority.** The v1 envelope carries descriptive
   metadata and source entries, validates every row within bounds, preserves
   unknown-year/null-rank semantics and round-trips extension data. Local IDs,
   holdings, credentials, approved matches, private notes, trust and access rights
   do not travel as authority. Imported weights are suggestions for review.

## 5. Rationale

This policy gives the feature the convenience of URL import without creating a
second trust boundary. Per-hop revalidation and static parsing make the source
untrusted evidence rather than executable configuration. Review-first defaults
protect the active edition from markup changes and pagination loss. Reusing the
repository's existing configuration, job and storage boundaries avoids a new
service or runtime while keeping fetched bodies out of PostgreSQL.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0107-C01 | Curation fetch limits and allowlists MUST be environment-only and read-only through the API; no request, source or import may change them. | V01 |
| ADR-0107-C02 | Every initial, redirect and pagination request MUST reject non-HTTPS, credentials, private/loopback/link-local/reserved/metadata destinations, unsafe DNS answers and unapproved hosts; validated addresses MUST be pinned. | V02 |
| ADR-0107-C03 | Fetching MUST enforce page/total bytes, page count, redirect, timeout, entry and per-origin bounds and MUST fail closed on truncation, type mismatch, blocked access or over-limit expansion. | V03 |
| ADR-0107-C04 | Parsing MUST be static and bounded; scripts, macros, external entities/links and spreadsheet formulas MUST NOT execute or trigger implicit network access. | V04 |
| ADR-0107-C05 | Pagination MUST detect loops, repeated or missing pages and count discrepancies; a partial edition MUST remain labelled, reviewable and unscored by default. | V05 |
| ADR-0107-C06 | A failed, cancelled or incomplete import MUST NOT replace the active edition or be reported as a successful empty refresh. | V06 |
| ADR-0107-C07 | Scheduled checks and trusted refresh MUST default off and enforce the approved guardrails; any breach MUST return to review and one change notification at most. | V07 |
| ADR-0107-C08 | Raw page bodies and uploaded binary files MUST NOT be stored in PostgreSQL; optional captures use bounded managed storage, and drafts contain normalized text facts. | V08 |
| ADR-0107-C09 | Portable imports MUST validate all rows and preserve null years, unknown ranks and source evidence; imported settings MUST NOT grant trust or access. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- URL import is available without a browser extension, external service or
  publisher-specific credential.
- The same policy protects both single-page and bounded multi-page collection.
- Every import has a reviewable draft, diff and failure reason.

### Negative consequences and risks

- Some JavaScript-only or authenticated publishers remain unsupported; operators
  must use clipboard/file fallback.
- Static templates need maintenance when publisher markup changes.
- Scheduled refresh adds background network traffic and requires operator tuning.

### Compatibility and product behavior

This is additive. It introduces no new listener surface. Existing ingestion,
storage and artwork fetch paths keep their own policies. New environment variables
are optional and default to the documented safe policy. Imported Curation weights
and trust are reviewable suggestions, not authority.

## 8. Security, privacy and data integrity

The document fetcher treats every URL, redirect, DNS answer and response as
untrusted. It does not forward authentication material, does not follow automatic
redirects and does not use a browser engine. Parsers disable active content,
external entity resolution and implicit resource access. Evidence is escaped text
and sanitized canonical URLs; credentials and signed query strings are never
persisted. CSV/TSV export neutralizes spreadsheet formula prefixes in untrusted
text while preserving exact values in structured JSON. Uploaded XLSX archives are
bounded before expansion. Audit records identify actor, revision and sanitized
change summary without high-cardinality titles or private content.

## 9. Performance, memory and operational implications

Parsing is streaming or bounded to configured limits. Import jobs use the existing
durable job system and scheduler; requests never block on remote extraction or
scoring. Per-origin concurrency and backoff bound outbound impact. Operator
visibility includes import outcomes, document/row counts, duplicate rate, review
backlog, failures by stable category, throttling, queue lag and generation age.
Performance and scale evidence is recorded under the T20 qualification harness;
no target in this record is a claim of measured production performance.

## 10. Implementation, migration and recovery

Source, import-run and import-row state are additive migrations after `0123`
registered manually with the API migration runner. Parsers and fetchers are
behind explicit traits so tests inject synthetic documents and local servers.
The implementation may add only the parser dependencies approved by the
repository's dependency and license policy. A failed activation preserves the
previous edition; repair can retry as a new import attempt or correct the draft.
A backup/restore and derived-data rebuild must not require publisher access.
The detailed sequence, limits and acceptance cases are in the implementation plan.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0107-C01 | Configuration and API authorization tests | Environment values exposed read-only; no mutation route exists | Planned |
| V02 | ADR-0107-C02 | Local mock DNS/server tests for redirects, IP classes, mixed answers and allowlists | Every hop is validated and pinned; unsafe destinations fail | Planned |
| V03 | ADR-0107-C03 | Bound, truncation, timeout, encoding and compression tests | Failure is explicit; no empty success or prior-edition replacement | Planned |
| V04 | ADR-0107-C04 | Static parser and malicious spreadsheet/HTML fixtures | No script/formula/macro execution or remote load | Planned |
| V05 | ADR-0107-C05 | Multi-page loop, gap, duplicate and count-mismatch tests | Reviewable partial state, not automatic completion or scoring | Planned |
| V06 | ADR-0107-C06 | Failed/cancelled import and retry tests | Previous edition remains active; retry is safe | Planned |
| V07 | ADR-0107-C07 | Scheduler, trust-threshold and notification-dedup tests | Review on breach; one notification for one qualifying change | Planned |
| V08 | ADR-0107-C08 | Migration/schema and storage-path review | No document body in PostgreSQL; optional capture stays managed | Planned |
| V09 | ADR-0107-C09 | Portable round-trip and untrusted-config tests | Null/year/rank evidence preserved; no imported authority | Planned |

No live publisher smoke test is part of ordinary automated verification. Local
structural analogues cover the required observations; live qualification remains a
separate, explicitly recorded activity.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0073](0073-read-only-configuration-and-doctor.md) | Exposes the new environment settings read-only |
| Refines | [ADR-0096](0096-public-https-artwork-image-fetch.md), [ADR-0103](0103-bounded-revalidated-redirects-for-manual-artwork-url-fetch.md) | Reuses the public-DNS, pinned-socket and hop-revalidation model for documents |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Keeps document bodies out of PostgreSQL |
| Related | [ADR-0099](0099-administrative-sidecar-file-inspector.md) | Bounded transient parsing pattern for untrusted local input |
| Related | [ADR-0104](0104-local-musicbrainz-postgresql-mirror.md) | Optional enrichment; import works unconfigured |
| Requirement | [IMPORT](../../design/curations/IMPORT.md), [OPERATIONS](../../design/curations/OPERATIONS.md), [SPEC](../../design/curations/SPEC.md) | Normative import, safety and storage requirements |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-24 | Proposed and accepted | Project owner | Direct owner instruction authorizing Stage S1 for the architecture ratified at `ab832af`; additive record |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It records the owner-authorized import and
fetch policy. Exact parser crate versions, internal trait names and source-profile
storage details are bounded implementation choices subject to dependency policy.
Live publisher behavior is not promised; the required acceptance evidence uses
locally authored structural analogues and documented optional smoke activities.
