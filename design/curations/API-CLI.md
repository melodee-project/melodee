# API and CLI requirements

**Proposed operations.** Verify names, route collisions, permission types, pagination and error envelopes against the current repository before coding. This document is a design input. The authoritative OpenAPI artifact remains `api/openapi/v1/openapi.json`. No command or route here implies existing implementation.

## Native administrative operations

Paths below are relative to `/api/v1/admin`. Reuse existing job, audit, scheduling and reporting operations wherever they suffice. Define focused typed payloads, explicit nullability, maximum lengths, revision tokens, pagination and machine-readable errors. Generate bindings from the authoritative contract. **Incremental contract rule:** because `melodee-cli` enforces generated OpenAPI operation coverage (`ADR-0031`, `cli/src/contract.rs`) and `admin-ui` runs `contract:check` and response validators, never land unimplemented stub routes in `api/openapi/v1/openapi.json` upfront — add each slice's OpenAPI operations, run `make contracts`, regenerate consumer bindings and wire CLI coverage in the same commit.

| Surface | Proposed semantics |
|---|---|
| `GET /curations` and `GET /curations/{id}` | Authorized index and summary including artwork, active edition, provenance, counts, eligibility, revision and recalculation status |
| `POST /curations` and `PATCH /curations/{id}` | Create manual draft or update reviewed metadata. Expose archive and restore as explicit revision-checked operations. |
| `GET /curations/{id}/entries` | Edition, entry locator, original rank, tier, status, search, filters, sort, tab counts, reference and canonical IDs, cover, global score and preference |
| `GET /curations/{id}/editions` and edition comparison | Immutable history, semantic differences, activation preview and switch with revision and confirmation |
| `/curation-sources` | List, inspect, create and revise source policies. Separate mutation permission for trust and network configuration. |
| `POST /curation-imports` | Accept one URL, pasted data, manual data or uploaded input. Return job and import IDs. Apply input-specific limits. |
| `GET /curation-imports/{id}` and draft rows | Stage, parsed metadata, page manifest, diagnostics, editable draft, diff and review fingerprint. Separate endpoints for row edits, cancellation and retry. |
| `POST /curation-imports/{id}/apply` | Publish exactly the reviewed revision with idempotency and stale-base protection. Provide a distinct refresh-preview action per Curation. |
| `/curation-references/{id}` | Details, evidence, candidates, memberships, actions to confirm, reject, correct, merge or unlink in Core (plus post-merge split in Extended `CUR-15`). Preview consequential changes. |
| `PUT /curation-references/{id}/preference` | Set neutral, Wanted or Ignored using expected revision. Add bounded bulk preview and apply. |
| `GET /releases/{id}/curations` | Paginated active cards, aggregate summary, optional edition history. Also expose lookup by reference and Artist. |
| `GET /reports/curation-missing` | Deduplicated filtered rows, summary, full compact CSV, expanded export and artist-only variant |
| `GET /reports/acclaim` and `GET /reports/acclaim/{referenceId}` | Ranked results and score breakdown by scope, profile and generation |
| `/reports/curations/*` | Overview, coverage, appearances, progress, overlap, sources, plans and supported dimensions as defined in Reports |
| `POST /curations/reconcile` and `POST /curations/recalculate` | Authorized, cancellable existing jobs. Support scoped repair, preview, progress and result counts. |

### Common query model

- Select Curations by repeated IDs, edition when allowed, Source, genre, period, classification and visibility. Within a Curation use `rankLte`, tier, status, preference and search. For aggregate results expose `scoreScope=global|selected`, `minCurations`, `minSources`, `minScore`, year range, Artist availability, ordering, limit and tie behavior. A selected score scope requires explicit membership criteria. Validate contradictory combinations.
- A public entry link must be resolvable under authorization even if its default page changed. Use opaque identifiers. A missing canonical Release ID is valid for a confirmed reference. Keep status, preference, match state, source position and published rank distinct.
- Expose snapshot, as-of time, totals, next cursor and stale state. Bind opaque cursors to caller, query, sort and input generation. Report expired or conflicting cursors clearly. Exports reuse the same filters and data snapshot across all pages.
- Use exact points as decimal strings or another contract-approved lossless representation. UI and CLI display server-computed ranks. Keep nulls for absent facts. Structured warnings carry stable codes, affected row IDs and actionable explanations.
- Return accepted jobs for asynchronous work. Distinguish authentication, forbidden access, unknown resources, stale edits, oversized input, unsupported format, validation, rate limiting and source failure. Reuse existing error/status conventions. No raw upstream responses, stack traces or secrets in errors.

### Illustrated calls

```http
GET /api/v1/admin/curations/{id}/entries?rankLte=10&status=missing&sort=rank
GET /api/v1/admin/reports/curation-missing?minCurations=2&sort=-curationCount
GET /api/v1/admin/reports/acclaim?scoreScope=global&limit=10
GET /api/v1/admin/reports/acclaim?scoreScope=selected&curationId={a}&curationId={b}&limit=10
```

Illustrative logical missing row from the fixtures, using a symbolic reference ID.

```json
{
  "referenceId": "paper-satellites",
  "releaseId": null,
  "artist": "North Window",
  "release": "Paper Satellites",
  "year": 1980,
  "curationCount": 3,
  "bestRank": 2,
  "status": "missing",
  "preference": "wanted"
}
```

## CLI

Follow the installed administrative command structure, profile and credential store. These are proposed invocations. Keep the CLI API-only. A file argument uploads the selected local input. The server fetches URLs, resolves identities and calculates scores.

```bash
melodee admin curation import --url "https://digitaldreamdoor.com/pages/best_metal-prog-alb.html" --preview
melodee admin curation import --file examples/sales-1980.melodee-curation.json --preview
melodee admin curation preview "$IMPORT_ID" -o json
melodee admin curation apply "$IMPORT_ID" --revision "$REVISION" --yes
melodee admin curation list
melodee admin curation show "$CURATION_ID" --top 10 --status missing
melodee admin reports curation-missing -o csv --out missing.csv
melodee admin reports curation-missing --min-curations 2 --artists-only
melodee admin reports acclaim --limit 10 -o json
melodee admin reports acclaim --limit 10 --missing --genre "Progressive Metal"
melodee admin curation explain "$REFERENCE_ID"
melodee admin curation refresh "$CURATION_ID" --preview
melodee admin curation reconcile --preview
melodee admin jobs watch "$JOB_ID"
```

Cover source management, manual drafts, edition comparison, corrections, bookmark/ignore, scores, exports, refresh and repair through typed operations or the existing generated operation surface with equivalent safety. Document the mapping and test it. Do not silently use the first page for an export. Support all pages on demand, bounded streaming, cancellation, explicit confirmation for applying a reviewed revision, stable exit semantics and safe file replacement. Machine data belongs on stdout and progress on stderr. A noninteractive command without confirmation fails closed. Never auto-replay a mutation after an ambiguous timeout. Query job or operation state first.
