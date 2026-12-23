# Melodee | Artwork implementation prompts

**Use one assignment per coding-agent run.** Attach the current Melodee Artwork PRD and provide the common instructions plus the selected assignment. Prompt 0 can run on its own with the PRD. Later prompts consume the preceding implementation and its evidence. Reconcile drift against the actual checkout before editing. The earlier all-in-one artwork specification is useful technical background. This sequence defines the boundaries for each run.

| Run | Outcome | PRD proof |
| --- | --- | --- |
| 0 | Establish the current behavior, safe extension points and identifier coverage | Baseline for A–I |
| 1 | Recover missing artwork independently of audio acceptance and protect publication | A, B, I |
| 2 | Deliver one usable Release lookup through the Admin UI | B, C |
| 3 | Add Artist lookup, music-provider fallback and post-ingest automation | A, C, I |
| 4 | Flag, replace and restore an individual image safely | B, D |
| 5 | Select covers across pages and fill a complete discography | E |
| 6 | Run bounded nightly discovery and qualify scale | F, G |
| 7 | Add optional reviewed alternatives and gallery editing | H and gallery cases |

Runs 1–6 deliver the requested core workflow. Run 7 is an optional extension. If a run needs more than one reviewable change, preserve its outcome and evidence across smaller changes. Keep unrelated later features out of the current review.

## Common instructions to give the coding agent

Work in the official melodee-project/melodee monorepo. Read the supplied PRD and the selected assignment. Follow root and affected component AGENTS.md, design/ADR/README.md, the current ADR index, applicable records and api/design/DECISIONS.md. Inspect the actual branch, status, baseline and previous evidence. Preserve unrelated edits. Use the assigned work branch or create one before the first edit on main. Do not invent an approval, ADR number or version. No push, release, deployment or access to production data, credentials, NAS or personal media. Use disposable PostgreSQL, storage and synthetic fixtures. Keep external requests out of routine tests.

Implement the specified outcome and prove it through real application paths. For each change, reproduce current behavior, add relevant failing tests, implement the minimum complete change and rerun regression tests. Include migration, fresh-install and upgrade evidence when applicable. Reuse existing scheduling, storage, transport, permissions, authorization, observability and UI patterns. No second queue service, separate database or browser-side provider credentials.

The Rust API owns all state and outbound calls. Follow the existing public-ID, capability, scope, CSRF, same-origin and redaction rules. Treat provider responses and files as untrusted. Keep original images and derivatives out of PostgreSQL. Do not weaken manual URL-fetch policy or introduce network access into playback. Keep unrelated owner kinds and clients compatible.

For each applicable contract change update the authoritative api/openapi/v1/openapi.json, regenerate derived artifacts through repository tooling, run make contracts and make contracts-check in the correct build order and keep all consumers synchronized in the same change. Update applicable Unreleased changelogs, operator documentation, configuration examples and status. Run focused tests, affected component gates, make versions, make check and the strict gate when supported. Report every gap. Do not claim end-to-end or live provider coverage from mocks alone.

End with the baseline and resulting revision or working-tree status, changed paths, applicable ADRs, literal commands and results, PRD proofs demonstrated, remaining defects, configuration and rollback steps, and the evidence location for the next run. Distinguish implemented, tested with fixtures and qualified against real services. Complete the assigned run and stop before the next run.

---

## Prompt 0 · Establish a trustworthy baseline

Perform a read-only engineering assessment for Melodee artwork discovery and replacement. Produce a Markdown report in your response. Do not edit the repository, create migrations, change versions or begin implementation. The implementation-only instructions above do not apply to this assessment.

1. Trace the actual code from inbound discovery to primary and additional artwork, cleanup receipts, derivative publication, reporting, current-image reads and the Artist Overview. Trace the worker, schedule, permissions, provider circuit, typed configuration and contract generation paths. Cite files, symbols and line ranges at the inspected revision.
2. Investigate three hypotheses. An active additional image may be presented as the primary when newer gallery rows exist. The Artist missing filter may only cover the loaded page. An automatic lookup may overwrite a later manual upload if absence is checked outside the publication lock. Mark each confirmed, disproven or unresolved. Identify any separate role ambiguity in restore and current-source reads.
3. Determine where accepted MusicBrainz Artist, Release and Release Group identifiers actually enter and persist through sidecar parsing, tags, ingestion, metadata lookup and canonicalization. Distinguish available schema from populated evidence. Use synthetic examples. If real coverage is unknown, provide a read-only aggregate diagnostic for later authorized use, without running it on production. Explain how a Release lacking an ID can be matched safely or left unresolved.
4. Compare the relevant C# workflows in melodee-net if available. Record transferable behavior and missing user outcomes. Identify access gaps without blocking the Rust assessment.
5. Map each PRD requirement to existing code, gap, proposed change and test. List controlling ADRs, conflicts, boundaries needing a new decision, minimum migrations and contract implications. Explain which job and metadata machinery can be reused and where it cannot meet the requirement. Identify any missing dependency for the first working Release lookup.
6. Return the smallest implementation plan for Prompt 1 and the exact test commands discovered. Flag material decisions and blockers separately from routine implementation choices.

7. Trace ART-09 through automatic watcher children, explicit ingestion, retry, early source and probe failures, review-only paths, weaker duplicates, all-rejected reports, unchanged inputs and source movement. Inspect `report.outcome.has_effects()` in `api/src/job_handlers.rs`, lazy resolution and `attach_cover_for_report` in `api/src/ingest/pipeline.rs`, and Artist/gallery helpers that expect a Release ID. Identify a safe point to collect evidence before audio failure or quarantine. Locate the existing read-only owner lookup and distinguish it from identity creation. Identify every receipt, review, reporting and cleanup rule that must remain tied to the true audio outcome.

**Exit evidence** — Current-state matrix, confirmed code references, identity evidence trace, reproducible test approach, and a short list of changes to the later assignments if the checkout differs. Do not infer identifier coverage from the existence of a table.

---

## Prompt 1 · Local ownership and conditional publication

Implement ART-01's local discovery behavior and the shared publication protections from ART-03. Use the assessment to locate the real paths. Start with api/src/ingest/cover.rs, api/src/job_handlers.rs, api/src/artwork.rs, api/src/store/artworks.rs and the Admin UI OwnerArtworkPanel.

- Fix confirmed current-primary ambiguity across reads, report predicates, current source, thumbnail and UI. Preserve active additional inventory. Never assume the newest item on the first page is the primary.
- Extend existing discovery for case-insensitive conventional names, numbered band photographs and logos. Preserve legacy covers, safe embedded fallback, direct-child boundaries, source identity, no-follow and read limits. Record purpose independently from primary/additional role. Unknown legacy purposes stay unknown. Preserve originals and ensure janitor receipts account for newly retained files.
- Add conditional publication for missing-only and expected-revision operations, preserving intentional manual writes. Serialize competing paths under the existing owner lock. Recheck owner, locks and expected primary within the transaction before retirement. Prepare outside the lock, preserve existing gallery items and safely reclaim abandoned unreferenced outputs.
- Build deterministic integration tests with a barrier between preparation and commit. Exercise a manual upload winning the race, two simultaneous fills, more than 25 gallery rows, missing-only reporting, corrupt files and folder cleanup. Do not add external providers yet.

### Mandatory ART-09 implementation in this run

1. After a Release root is safely identified, inspect local artwork independently of the audio acceptance path. Cover early returns as well as a completed report with zero effects. Collect or durably stage eligible candidates before quarantine or consumption can make them inaccessible. Use verified volume and source identity. Never publish on cancellation, a lost lease or an unsafe root.
2. Use an existing proven owner when available. Otherwise perform read-only matching against existing active owners using trusted sidecar evidence, accepted IDs, readable tags and corroboration. Resolve Artist and Release independently. Allow attaching directly to a confirmed Artist without a Release ID. Never create an empty Release or placeholder Artist. When only one owner is ambiguous or one candidate fails, continue processing the other.
3. Use a shared, idempotent artwork publication path for both successful and rejected audio. A committed artwork change must survive an audio rollback. Recheck the current primary and user locks inside the owner lock. Preserve eligible distinct additional images. Do not weaken audio success predicates, clear reviews, bump Track counts or grant cleanup rights. Record separate per-owner outcomes even when no normal audio report exists.
4. Load the inbound addendum and its ART-09 scenarios. Exercise real ingestion against disposable catalog owners with empty primaries, readable synthetic images and deliberately unusable media. Prove both the handler and watcher behavior, including a pre-report failure. Assert delivered bytes and unchanged audio state after retries. A classifier-only test cannot satisfy this requirement.

**Exit evidence** — PRD A, B and I with actual stored bytes, IDs, revisions and Admin UI observations. Explain how future asynchronous publication can call the same conditional path.

---

## Prompt 2 · Ship one complete Release-cover lookup

Implement ART-02 for a Release with a verified MusicBrainz Release ID. Deliver a working **Find cover** action, durable request, worker, real Cover Art Archive adapter, conditional publication, pending/result UI and provenance. Use the production path against a controlled provider fixture.

- Reuse or introduce the smallest typed provider interface needed to separate discovery, identity evidence, image validation and publishing. Define disabled, automatic and review-required behavior. Only automatic providers may publish without operator selection. Expose order, original-size limits, enablement and health using established configuration patterns.
- Use the existing Release identifier evidence found in Prompt 0. If absent, implement a bounded evidence-preserving route from supported inputs for a verified ID. Test it through ingestion. An unrelated UUID or unsupported tag must fail safely. Never depend on hand-inserting IDs for the end-to-end demonstration.
- Authorize the request, deduplicate repeated clicks and retain results across restart. Handle cancellation and lease expiry. Reuse the job and operation model. Keep enough owner-level work identity to attach future batches without building the entire bulk UI.
- Use the documented Cover Art Archive Release listing. Select qualified front artwork. Reject back art, malformed content, placeholders, undersized originals and excessive decoded sizes. Try the next candidate. Implement required, tightly bounded provider-specific HTTPS redirects with destination validation on every hop. Preserve the stricter manual URL behavior. Apply shared request budgets, redaction and retry handling.
- On completion refresh the Admin UI without requiring cache clearance. Explain missing identity, no eligible provider, no suitable front, transient failure, stale target and success distinctly. Keep manual upload and fetch usable.

**Exit evidence** — Import a synthetic Release with a verifiable ID. Find a 1200 × 1200 front, navigate away, reload and inspect the delivered image. Show ordered requests, persisted provenance, original and derivatives. Repeat with invalid responses, no ID, duplicate clicks, interruption and a manual upload during download. Prove no overwrite and no external call when disabled.

---

## Prompt 3 · Artist lookup, provider fallback and post-ingest discovery

Complete ART-01 and ART-02 for both owner kinds. Use the manager shipped in Prompt 2. Implement actual fanart.tv and TheAudioDB adapters for supported purposes, plus the verified Cover Art Archive Release Group fallback. Validate current provider contracts, access conditions, attribution and retention before enablement. Keep unavailable providers disabled with actionable status. No hard-coded demo credentials.

- Resolve accepted Artist and Release identities first. Add bounded, optional metadata resolution for missing IDs using actual supported evidence and shared limits. Preserve corrections and rejected matches. Never auto-accept a name-only Artist, transfer artwork across related Artists or conflate Release and Release Group IDs. Cover both resolvable and unresolved no-ID cases.
- Implement per-purpose provider ordering and trigger controls. Test within-provider candidate rejection and cross-provider fallback. Stop after the first qualifying result. A 429 can yield to another provider. If no provider succeeds, distinguish conclusive misses from deferred work and configuration issues.
- Add **Find Artist image** and enqueue unresolved Artist and Release fills after local attempts for verified eligible owners, including existing owners with no accepted Tracks. Do not require committed audio effects. Suppress external lookups for images recovered locally and recheck before dispatch. Coalesce simultaneous imports for a shared Artist. A late valid local image should satisfy or invalidate queued missing work. Do not delay ingestion completion or depend on consumed inbound files.
- Measure request counts, cache/coalescing, disabled mode, trigger limits and effects on ingestion. Verify a real-image decoding path with fixture responses, including a 2000 × 400 banner, distinct Artist logo and genuine photo.

**Exit evidence** — PRD A, C and I, representative true and false identity cases, exact provider call sequence, no subsequent calls after success, and zero playback network requests. Show recovery when one adapter is unavailable.

---

## Prompt 4 · Flag, replace and restore

Implement ART-03 and ART-07 on Artist and Release detail pages and shared artwork administration. Keep a missing-only fill and an intentional replacement distinct at every layer.

- Record reason, target artwork ID, revision and reversible owner-specific exclusions. Preserve manual images unless explicitly selected and confirmed. Respect hard locks. Protect against stale refresh, merge, retirement, manual changes, cancellation and lease loss.
- Implement digest and conservative visual comparison. Incorrect rejects re-encodes, Poor quality allows a verified improvement, and Different image skips equivalents for the current request. Add fixtures for near-duplicates, genuinely different similar covers and low-detail upscales. Send uncertainty to review.
- Show source, dimensions, result, retry, dismiss and previous revisions. Support safe restore as a new revision with derivative regeneration when required. Show a clear result after reload, including when every candidate fails.
- Implement durable retry of transient replacement failures independently of the nightly missing-only sweep. Keep history, cleanup, cancellation and prior manual exclusions consistent on restore.

**Exit evidence** — PRD B and D. Capture before/after bytes and revision history, UI states and failure cases. Demonstrate no lost primary or altered gallery when no replacement qualifies.

---

## Prompt 5 · Bulk actions from Artist Overview

Implement ART-04 and ART-05 using the existing grid and list. Reuse single-target decisions and publication. Do not implement a client loop over individual HTTP calls.

- Share the server-side Artist membership and missing-primary predicate with the count and paginated list. Include explicit Release credits once. Resolve each Release with its actual main Artist and identity. Preserve existing pagination and sorting contracts.
- Add accessible checkbox selection across pages, counts of hidden selections, Select this page and Clear selection. Reset on Artist change. Show separate missing, existing, manual and locked counts when confirming. Distinguish selection from the independent all-missing action. Expose unknown counts without implying zero.
- Securely validate submitted IDs, Artist membership and expected image state. Reject invalid scopes and stale replacement intent. Resolve all missing on the server with stable membership and bounded enumeration. Simultaneous fills remain protected at publication.
- Deliver a persistent batch receipt, progress, individual reasons, retry and cancellation. Coalesce shared work across submissions without one canceled batch losing another batch's work. Update thumbnails and global counts on completion.

**Exit evidence** — PRD E using the exact 61-Release fixture. Include browser evidence for both views, keyboard operation, hidden selections, stale confirmation, repeated submissions, wrong-owner attempts and navigation during background work.

---

## Prompt 6 · Nightly discovery and rollout qualification

Implement ART-06 using the real scheduler and existing owner-level work. Add **Find missing artwork** to job administration. Include local-time scheduling, Run now, Preview, Pause, Resume, Cancel, last-run totals and a link to filtered details.

- Install one durable schedule idempotently. Preserve pauses and operator changes across upgrades. Exercise overlap, downtime, repeated startup, missed runs, time zone changes and daylight-saving transitions. Preview may read indexed catalog data only. It must never call providers or enqueue image changes.
- Apply the PRD's configurable limits. Use indexed keyset queries and durable progress for both owner kinds. Deduplicate active work, preserve capacity for interactive requests and avoid repeatedly selecting the same unresolved owners. Give negative cache entries finite expiry and version them against relevant evidence.
- Demonstrate the difference between a rate limit, invalid credentials, provider outage, exhausted budget, missing image and unavailable storage. Respect Retry-After and shared cross-worker budgets. Include next eligibility, backlog and per-source totals. Cap retention of evidence and logs.
- Benchmark a disposable dataset at the PRD scale with matching baseline and candidate workloads. Capture query plans, worker memory, duration, queue pressure, outbound request counts and ingestion impact. Investigate regressions. Verify fresh setup, migration twice through supported startup, rollback by disabling discovery, and normal manual operation afterward.
- Provide an operator rollout procedure from dry run to limited sample to scheduled use, with stop conditions for false positives or abnormal request volume. Distinguish any unperformed live qualification.

**Exit evidence** — PRD F and G plus the complete core regression matrix A–G plus I, coverage gaps and deployment documentation. No production activity.

---

## Prompt 7 · Optional reviewed alternatives and gallery selection

Implement ART-08 and the separate additional-image selection extension once the core is stable. Keep these as individually reviewable changes.

- Add **Search for alternatives** with permitted previews, evidence, source, dimensions and safe operator selection. Revalidate selected images under the same rules as automatic publication. Include review-only providers only when explicitly requested. Never expose third-party credentials to the browser.
- Add verified Artist-to-Wikidata-to-Wikimedia Commons resolution with per-file licensing and attribution support. Evaluate Brave Image Search separately. Require explicit enablement, hard request and spending limits, and permitted preview, retention and import behavior. If the terms do not support an operation, omit that operation and state why. Never scrape search result pages. Do not add direct Google, Bing or Amazon acquisition.
- Support multi-selection of Artist gallery images by exact owner, image ID, revision and purpose. Require distinct qualifying replacements. Serialize writes safely, update only the selected additional rows and preserve every other image. Use manual review for uncertain legacy purposes.

**Exit evidence** — PRD H plus negative authorization, retention and budget tests. Show that expired previews, rejected choices, duplicate gallery candidates and stale selections cannot mutate the wrong image. Report separately which integrations are implemented, configured and live-qualified.
