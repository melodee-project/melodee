# Operations, privacy and quality requirements

## Authorization model

Use the API's existing browser session, CSRF/origin rules and automation credential controls. Validate server-side capability and scope for each operation, export, job, preview and direct link. Apply the intersection of credential scope and account permissions (`0012_operations.sql` capabilities and `api/src/auth/automation.rs` scopes).

| Activity | Interactive account capability | Automation bearer scope (in addition to account capability) |
|---|---|---|
| Read Curation entries, cards or references | `admin_reports` or `admin_catalog` | `catalog.admin.read` or `reporting.read` |
| Read reports or export data | `admin_reports` or `admin_catalog` | `reporting.read` |
| Edit entries, mappings, activation, per-Source weights or shared preferences | `admin_catalog` (no 5-minute step-up required per `ADR-0102`) | `catalog.admin.write` |
| Trigger or cancel fetch, schedule or repair jobs | `admin_catalog` or `admin_jobs` | `operations.write` or `catalog.admin.write` |
| Global outbound network, allowlist and fetch-limit configuration | Environment-only (`MELODEE_CURATION_FETCH_*`), projected read-only per `ADR-0073` (no runtime DB/UI mutation) | Not mutable via API |

No protected UI before verified administration access. No broad new permission inherited by listener clients. Perform authorization before resolving hidden resources, serving counts, reading caches or issuing links. Scope cancellation and actor-visible history. Recheck authorization at apply and scheduled execution. Do not grant access from imported configuration. Keep job credentials separate from source metadata.

## Safe URL and file handling

Adapt the public-address and redirect controls of [ADR-0096](https://github.com/melodee-project/melodee/blob/main/design/ADR/0096-public-https-artwork-image-fetch.md) and [ADR-0103](https://github.com/melodee-project/melodee/blob/main/design/ADR/0103-bounded-revalidated-redirects-for-manual-artwork-url-fetch.md) for a distinct document-fetch policy. The artwork authorization itself does not authorize general URL access.

- Allow public HTTPS by default on approved ports. Reject user information, local names, loopback, private, link-local, reserved, multicast, metadata destinations, IPv4-mapped bypasses and ambiguous address encodings. Enforce configured host restrictions. Reject mixed unsafe DNS answers. Pin the validated destination while preserving host and TLS certificate verification.
- Disable automatic redirects. Revalidate each hop and pagination request, cap redirects, track visited locations and restrict pagination to the approved origin or explicit configured hosts. Never forward service cookies, bearer headers, local files, ambient credentials or arbitrary caller headers.
- Respect access restrictions, site policy, throttling and retry guidance. No sign-in automation or bypass. Disable active content, external entities, embedded resources and implicit network access by parsers. Render evidence as escaped text. Use safe link handling and do not hotlink source assets.
- Bound requests, raw and decoded bytes, parser depth, archive expansion, text length, page count, entries, wall time, concurrency and queued work. Reject type mismatches. Avoid network access from spreadsheet formulas and remote references. Disallow macros. Treat malformed inputs as errors, never empty successful refreshes.
- Proposed starting limits for evaluation are: **Core single-document fetch** — five redirects per fetch (`ADR-0103`), one page, 5 MiB decoded, 20,000 entries, 20 seconds per request and two concurrent requests per origin; **Extended multi-page crawl (`CUR-13`)** — up to twenty pages, 30 MiB total decoded across pages and three minutes per run. Configure global caps via environment variables (`MELODEE_CURATION_FETCH_*`, `ADR-0073`). Expose effective limits and actionable failures. Validate serialized configuration and show any truncation before approval.
- Generate spreadsheet-safe CSV/TSV including quoting separators, quotes, tabs and newlines. Neutralize leading formula characters including after whitespace or control prefixes in untrusted text cells, e.g. by a leading apostrophe. Keep unchanged values in structured JSON for lossless automation. Document the distinction. Prevent unsafe file paths and unreviewed overwrites.

## Retention and recovery

Retain normalized edition facts, provenance, matching decisions and minimum excerpts needed for review under operator policy. Default to discarding fetched page bodies after processing. Retain optional raw captures only when explicitly enabled, bounded and access-controlled in managed storage. Never store credentials or signed query strings in durable evidence. Prefer sanitized canonical links. Expire abandoned drafts and temporary exports with published settings. Keep aggregate history at useful granularity rather than per-request copies. Include data deletion, backup and restore procedures in operator documentation.

For failed import, inspect the step, source fingerprint and diagnostics, retry as a new attempt or correct the draft. For a bad activation, preview and restore the previous edition. For suspect ownership, reconcile the affected references before full repair. For score drift, compare contributions then regenerate in isolation. For a worker outage, resume durable work and compare pending revisions before clearing stale indicators. Support cancellation and safe retries without duplicate fulfillment. Preserve the previous coherent snapshot during repair.

## Observability

Record import outcomes, documents and rows processed, duplicate rate, review backlog and age, automatic match reversals, failures by stable category, source throttling, queue lag, affected references, score-generation age, reconciliation differences, export volume and report latency. Audit actor, time, target, revision and sanitized change summary for approvals, preference, merge, trust, restoration and weight edits. Avoid high-cardinality raw titles, source URLs, content and credentials in metric labels. Provide useful operator diagnostics without leaking another user's data.

## Performance qualification

Proposed test scale uses a synthetic library around 550,000 Tracks, 50,000 Artists, 100,000 catalog Releases, 1,000 Curations, 500,000 active entries, overlapping missing references and archived editions. Include a 37-card Release, a heavily referenced Artist, a 1,000-plus-entry chronology and a background ingest burst. Run with local and external PostgreSQL. Record hardware, build, database version, row counts, measured network latency, cold and warm runs, concurrency, timings and query plans.

| Measure | Initial target for review |
|---|---|
| Warm first page, 50 rows, five concurrent readers | p95 ≤ 300 ms API time for detail and global Acclaim, ≤ 500 ms for consolidated missing |
| Selected ranking of 20 Curations | p95 ≤ 1 second for first page on the reference deployment |
| Committed ingest to updated ownership | p95 ≤ 60 seconds under steady load, no manual action |
| Full report export | Stream or use bounded async export, with memory independent of total result size apart from bounded buffers |
| Full repair | Cancellable, measurable progress, resumable and no read outage or unbounded queue growth |

These are targets, not measured results. Benchmark the existing ingest path before and after. Sample at least 100 warm requests per primary route and report errors, p50 and p95. Inspect query counts and plans for per-entry lookups. Capture any missed target with remediation or explicit product disposition.
