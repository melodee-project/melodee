# Melodee artwork discovery and replacement

**Proposed design and implementation prompt for melodee-project/melodee**

Implement artwork discovery for Artists and Releases across the Rust API, ingestion, scheduled jobs and Admin UI. Use the same decision logic for automatic discovery, operator requests and nightly repair. Preserve manual uploads, manual HTTPS fetch, artwork history and additional images. Do not change the identity of an Artist, Release or Track as a side effect of finding artwork.

The operator should be able to open an Artist, flag a bad portrait, select several incorrect Release covers across pages, and request every missing cover in the discography. The operator can leave the page immediately. Returning later should show what changed, what was skipped, and why.

## 1. Product behavior

| Action | Target and effect |
| --- | --- |
| Find Artist image | Fill an empty Artist primary using trusted local evidence and then configured providers. |
| Find replacement | Look for a different image for this specific current primary. Allow a reason of Incorrect, Poor quality or Different image. |
| Find Release cover | Fill the Release primary. Offer the same replacement action when it already has a cover. |
| Find images for selected (N) | Use the explicitly checked Release IDs across pages. Fill empty slots and refresh selected existing covers. Show both counts before applying. |
| Find all missing covers (N) | Evaluate the complete Artist discography server-side. Leave every existing primary alone. Ignore page selection and filters. |
| Nightly artwork discovery | Find eligible Artists and Releases without a current primary. Retry unresolved work on a controlled schedule. |
| Restore previous | Make a retained earlier primary current again as a new revision, after validating that it still belongs to this owner and can be served. |

Treat a flag as a durable request with a recorded target, reason, progress and result. The user should never need to remove an image to trigger a search. Keep the current image available through lookup, download and validation. If the search fails or confidence is insufficient, retain it and explain the outcome.

Examples of useful result text include “Replaced from fanart.tv · 1000 × 1000”, “Kept current image · only the same image was found”, “Needs review · two Artists share this name” and “Deferred · provider rate limit · retry at 03:20”.

### Proposed defaults to expose as settings

| Use | Minimum width × height | Preferred | Automatic use |
| --- | --- | --- | --- |
| Local Release front or embedded cover | 300 × 300 | 1200 × 1200 | Preserve the current local size floor |
| Local Artist photo | 300 × 300 | 1000 × 1000 | Preserve the current local size floor |
| Downloaded Release front | 600 × 600 | 1200 × 1200 | Near-square, correct Release |
| Downloaded Artist portrait or group photo | 600 × 600 | 1000 × 1000 | Suitable square crop, correct Artist |
| Artist logo | Separate settings | Preserve transparency and original proportions | Additional artwork only by default |

These are starting values. Support independent width and height settings per purpose and origin. Apply them to decoded, orientation-corrected original pixels. Require **both** dimensions. A 2000 × 400 banner fails a 600 × 600 minimum. Do not upscale to pass. Preferred sizes rank candidates within a provider. A qualifying first provider wins even if a later provider might have something larger. Never evaluate the 100/250/500 delivery variants as original quality. Changing a threshold does not retroactively replace existing images.

## 2. Integrate with the current repository

Inspect the actual checkout and instructions first. The inspected default branch identified itself as 1.16.0. Reconfirm all paths and behavior at the work revision. Follow root and component AGENTS.md, the ADR policy and index, api/design/DECISIONS.md and governing records including ADR-0054, ADR-0065, ADR-0066, ADR-0067 and ADR-0096. Record any new decision using the current template and actual next available number. Do not invent approvals. Use the assigned work branch or create one before editing main. Use disposable resources and synthetic media. No production changes, publishing, pushing or deployment.

| Existing code | Integration point |
| --- | --- |
| [Local discovery](https://github.com/melodee-project/melodee/blob/main/api/src/ingest/cover.rs) and [ingestion jobs](https://github.com/melodee-project/melodee/blob/main/api/src/job_handlers.rs) | Extend existing cover, Artist photograph and gallery handling. Evaluate local artwork independently of audio effects, including rejection paths. Queue missing work only for verified eligible owners after local attempts. |
| [Artwork publication](https://github.com/melodee-project/melodee/blob/main/api/src/artwork.rs) and [inventory](https://github.com/melodee-project/melodee/blob/main/api/src/store/artworks.rs) | Reuse validation, derivatives, volume storage, revisions, primary/additional roles and per-owner locking. |
| [Provider fetch](https://github.com/melodee-project/melodee/blob/main/api/src/provider_artwork.rs) and [metadata](https://github.com/melodee-project/melodee/blob/main/api/src/metadata.rs) | Separate provider search from the existing administrator-supplied URL download. Reuse applicable outbound protections, cache, decision and request-budget mechanisms. |
| [Reports](https://github.com/melodee-project/melodee/blob/main/api/src/store/reports.rs) and [catalog queries](https://github.com/melodee-project/melodee/blob/main/api/src/store/query.rs) | Share missing-primary predicates and the exact Artist discography membership rule. |
| [Operations](https://github.com/melodee-project/melodee/blob/main/api/src/store/operations.rs) | Reuse durable schedules, job controls, leases, cancellation, retries and bounded progress. |
| [Artist Releases](https://github.com/melodee-project/melodee/blob/main/admin-ui/src/features/catalog/ArtistReleasesPanel.tsx) and [owner image panel](https://github.com/melodee-project/melodee/blob/main/admin-ui/src/features/catalog/OwnerArtworkPanel.tsx) | Add selection, actions and status in the existing grid, list and detail pages. |

Resolve these implementation details early.

- Inventory currently derives `current` from the retirement timestamp. Multiple additional images can be current. The owner panel takes the first current item in the newest 25 rows. Add or reuse a direct authoritative current-primary read, including its ID and revision. Verify `current_source`, thumbnails, history, replacement targets and reporting all use the intended role. Retain existing inventory semantics for other consumers.
- The Artist detail view fetches 25 Releases at a time. Its missing filter currently operates on that array. Use a whole-discography total and server-side filtering. The existing query includes main Artist **or** an explicit Release credit. Match that scope without duplicates. Always look up artwork using the actual Release and its credits, even when the operator navigated via a guest Artist.
- The current publication path serializes primary writes, but an earlier check for absence alone cannot protect a later publish. Put conditional checks inside the same transaction and owner lock as the primary swap.
- The local metadata snapshot interface is evidence plumbing. Verify actual available identifiers and coverage. Do not assume a populated MusicBrainz mirror or that every Release already has a typed external ID.

## 3. Local acquisition and ownership

**ART-09 is required.** Recover valid local images for existing Artists and Releases during both automatic and manual ingestion, even when every Track fails, is unchanged, is inferior to existing audio or goes to review. Account for early exits, missing Release reports and empty audio effects. Resolve each owner independently by read-only matching. Never invoke a create-or-resolve path just to attach artwork. Capture local candidates before source movement and publish each qualified missing image under its own conditional write. Preserve established distinct additional images. Do not let failure on one owner block the other.

Record artwork results separately from audio outcomes. Keep rejected audio rejected and reviews open. Never treat a recovered image as a committed Track, a completed ingest receipt or permission to consume the drop. A retry must neither import duplicate artwork nor replace a newer manual selection.

1. Keep the current ordered Release stems `cover`, `front`, `albumart`, `album`, `art`, `folder`, applicable legacy fronts and embedded-picture fallback. Prefer an explicit front over another picture type. Exclude known back covers, discs, booklets, logos and Artist photos. Preserve supported legacy additional artwork.
2. Recognize `artist.jpg`, `band.jpg`, `Band 01.jpg`, `band02.jpeg`, `band-03.png` and established legacy Artist names. Match conventional stems case-insensitively with bounded numbered suffixes. Avoid prefix or substring guesses for primary discovery. Keep root precedence and deterministic filename ordering. An invalid candidate must not stop the next one.
3. Recognize `logo.jpg`, `logo.png` and supported equivalents as Artist logos. Keep purpose (portrait, logo, front, other) separate from storage role (primary, additional). A logo alone leaves a portrait search eligible. Preserve the uncropped source. Unknown legacy additional imagery cannot be promoted based on dimensions alone.
4. Evaluate Artist and Release independently. Associate an Artist file only with a uniquely attributable non-system main Artist. Do not copy a compilation image to all contributors. Respect the existing release-root boundaries, direct-child cover-root rules, limits and storage identity checks. Skip symlinks, hidden entries, unsafe paths and unrelated sibling directories.
5. Validate actual media type through the full pipeline. Verify JPEG/PNG across all paths. A WebP suffix accepted by filename discovery does not establish WebP decoding support. Do not mislabel WebP as JPEG. Where WebP is enabled, explicitly support and test it end to end without altering unrelated upload policies.
6. Capture eligible files before inbound cleanup. Preserve additional images even when a primary exists. Include new file purposes in receipt, digest, cleanup and recovery tests. Never rely on a consumed inbound folder still existing at night. For existing owners, first consider verified inventory and any safely mapped local files still available. Do not crawl a NAS or reingest audio to find art.
7. If a primary is still missing, queue background work for that owner. Multiple incoming Releases for one Artist must coalesce. A short configurable Artist delay lets the rest of the import supply a local photo. A later local fill cancels or invalidates unnecessary remote work. No remote network calls on ingest, playback, catalog reads or thumbnail requests.


## 4. Artwork provider manager

Implement a typed API-side manager with separate ordered provider lists for each image purpose. Provider adapters expose supported purposes, required identifiers, configuration readiness and bounded candidate discovery. They return evidence and opaque image references. Only the manager decides acceptance and invokes publication. The browser never contacts third parties. Keep this in the existing application and worker infrastructure.

| Purpose | Proposed lookup order after suitable local sources |
| --- | --- |
| Release front | Cover Art Archive by exact Release → Cover Art Archive by verified Release Group when appropriate → fanart.tv album cover → TheAudioDB album image |
| Artist portrait | fanart.tv Artist thumbnail → TheAudioDB Artist thumbnail |
| Artist logo | Local logo → optional fanart.tv logo → optional TheAudioDB logo, only when specifically requested or enabled |

Implement real adapters. Give each a configuration switch, bounded timeout, per-provider concurrency and request budget, supported capabilities, credential status, sanitized errors and independent health. Allow a local-only deployment. Distinguish an operator-disabled provider from a missing credential and from a successful empty lookup. Explicitly configure remote access before sending catalog metadata externally. Show effective status and provider order in the existing administrative configuration surface. Do not hard-code public demo keys.

### Establish identity before ranking pixels

- Prefer accepted, correctly typed identifiers with supporting evidence. A MusicBrainz Artist, Release, Release Group and Recording have different meanings. Use each only where the provider expects it. Never use a Melodee UUID as an external ID. Respect corrections, rejected matches, conflicting identifiers and locks.
- If IDs are sparse, resolve once using available trusted local evidence and an enabled, bounded metadata lookup such as MusicBrainz. Cache the resolved evidence by entity and relevant metadata revision. Do not silently write accepted external IDs or change canonical metadata. Avoid adding a parallel identity system.
- An Artist name alone is insufficient. Without an accepted ID, require a unique normalized name or approved alias match supported by strong independent evidence, such as two matching distinctive Releases, or a verified linked Release credit identifying that Artist. A single returned search result is not proof of uniqueness. Treat Colin Hay, Colin Hay Band and Men At Work as separate owners.
- A Release needs an accepted exact identifier or a uniquely corroborated match. For text resolution require a verified Artist, exact normalized title or approved Release alias, compatible classification and corroboration such as original year plus track sequence or verified barcode. Preserve meaningful live, studio, soundtrack and compilation distinctions. A reissue date alone cannot invalidate an otherwise verified original.
- A verified Release Group can supply a representative front for Melodee's canonical Release when there is no edition conflict. Require edition-specific evidence where the catalog distinguishes editions. Do not replace a cover flagged as the wrong edition with another unverified group image. For virtual compilations, require evidence for the compilation itself. Never borrow the first Track's album cover.
- Hard conflict means reject. Ambiguous identity means try further evidence or providers and, if unresolved, return Needs review. Never let more pixels, a high provider search score or a popular same-name Artist override conflicting evidence.

### Evaluate candidates and stop

1. Load the current target, requested purpose, active locks, expected primary and exclusions. Exit if the request is stale or already satisfied.
2. Consider eligible local alternatives first. On refresh exclude the current image, rejected content and the original reference when appropriate. A local `cover.jpg` must not win again merely because it still exists.
3. For each enabled provider in order, apply the shared budget and query for bounded candidates. Prefer correct image type, verified identity and front/approval evidence. Rank by expected usable dimensions up to the preferred target, crop suitability and stable provider image ID. Ignore unknown dimensions until decoding. A candidate with a wrong purpose is ineligible.
4. Download a bounded number of promising candidates sequentially. Revalidate bytes, decode, purpose, actual dimensions, aspect ratio, crop and duplicates. Suggested starting limit of three candidate downloads per provider per owner. Reject placeholders, corrupt files, excessive pixel counts and known blank images. Continue if validation fails. For Release artwork start with a configurable width/height ratio of 0.85–1.18. Allow wider band photos when their delivery crop remains usable. Offer review when crop suitability is uncertain.
5. Before automatic replacement compare the original digest and a normalized visual fingerprint with the current and owner-rejected images. A re-encoded copy of an incorrect cover is still incorrect. Scope decisions to owner and purpose. Use near matches conservatively and test against false positives. For Poor quality, permit a genuinely higher-quality source of the same composition when it improves usable detail. Require a measurable improvement or review. For Incorrect, a correct smaller image meeting the configured floor may replace the wrong one.
6. Publish the first candidate passing all applicable checks. **Stop immediately after success.** Do not contact later providers. On a stale write, cancellation or storage failure, stop and handle that condition instead of searching for another picture. Record per-provider reasons, the winning source and original dimensions.
7. Distinguish a complete no-match from an incomplete search. A rate-limited provider can yield to the next enabled provider. If none succeeds and a viable provider was temporarily unavailable, defer with a due time. If all sources were conclusively exhausted, report No suitable image. Retain the existing primary in either case.

### Outbound behavior and provider references

- [Cover Art Archive API](https://musicbrainz.org/doc/Cover_Art_Archive/API) documents redirects and front-image metadata. The current manual URL fetch rejects redirects. Keep that behavior. Implement a separate bounded adapter policy for required HTTPS transitions only. Recheck allowed origin, destination, port, resolved public addresses and pinned connection at each hop. Respect operator host restrictions. Reject downgrade, credentials, unrelated hosts, redirect loops and private destinations. Never forward authorization across origins.
- [fanart.tv](https://api.fanart.tv/) separates Artist images and album artwork keyed by Release Group. Pin and test the actual API version. Keep logo, background, Artist thumb and cover fields separate.
- [TheAudioDB](https://www.theaudiodb.com/free_music_api) supports Artist and album lookups. Verify available fields, IDs, quotas and version for the configured access tier. Redact credentials even when embedded in URL paths.
- [MusicBrainz](https://musicbrainz.org/doc/MusicBrainz_API/Rate_Limiting) is an identity resolver. Set a meaningful application User-Agent. Respect the public service limit of at most one request per second across workers, including retries. Apply separate budgets to image services.
- Verify provider terms for caching, display, attribution and removal before enabling each integration. Store only necessary provenance and permitted content. Send minimal approved catalog fields. Never send private paths, source audio, user data or listening history.
- Bound metadata responses, redirects, image bytes, decoded pixels, processing time and temporary files. Reuse existing host policy, circuit state and media validation where compatible. Keep automatic traffic limited to configured provider destinations. Honor Retry-After, including delays longer than a worker should sleep. Persist the delay and release the worker. Do not retry invalid credentials per Artist.


## 5. Durable work, safe replacement and nightly discovery

Reuse PostgreSQL and Melodee's job infrastructure. Implement the smallest durable model that supports the following behavior. Use new additive migrations where needed and update every job-kind constraint, dispatch registry, control, schedule validator, backup path and administrative label affected. Avoid an unbounded stream of individual scheduled jobs.

- **Batch** records who requested what, trigger, scope, time, status, progress, counts and an opaque public ID. For “all missing”, persist the server-resolved work set or a stable bounded enumeration. Counts in a preview are advisory until the server confirms the batch.
- **Target** records owner kind and public ID, purpose, fill or replace intent, optional reason, expected primary identity and revision or explicit absence for primary work, exact additional artwork ID and revision for gallery work, source evidence revision, state, retry eligibility and result. Preserve per-batch visibility if multiple batches wait for the same work. Bound attempts and retain compact evidence rather than raw responses.
- **Provenance and exclusions** associate provider, typed entity and image IDs, local origin category, decoded dimensions, digest, attribution, decision evidence and applicable policy version with the resulting artwork. Store binary originals and derivatives through the storage boundary. Keep PostgreSQL free of image blobs. Make incorrect-image exclusions reversible and specific to the owner. “Different image” skips the current image for this search without permanently blacklisting it.
- **Concurrency** permits one active lookup per owner and purpose across workers. Repeated requests and replayed submissions must be idempotent. An explicit refresh takes priority over a compatible automatic fill and retains its stronger exclusions. A later fill must never turn into permission to replace. If requests are incompatible, re-evaluate after the active work and report stale intent. Respect cancellation of individual batches without losing work still needed elsewhere.
- **Publication** validates and prepares the original and derivatives before touching the current primary. Under the existing transaction-scoped owner lock, recheck active owner, expected primary ID and revision or absence, purpose, relevant identity evidence, user locks, cancellation, valid lease and duplicate status. Ensure competing manual and local writes use compatible serialization. For primary work, only then retire the former primary, insert the new revision, attach provenance and record success atomically or with a durable idempotent result. Primary operations never retire additional imagery. A confirmed gallery operation uses the same safeguards, conditionally superseding only the targeted additional row with a distinct replacement of the same purpose and role. Clean up abandoned storage objects only through safe reference-aware reclamation. Do not hold a database transaction open across network calls.
- **Manual edits win.** If a manual upload, merge, retirement, lock or primary change occurs while lookup runs, discard the stale result. Never redirect a pending replacement onto a merged target. Existing manual primaries can be refreshed only through explicit selection with a visible confirmation. Respect hard locks. Retain previous originals under the existing retention model. Restore must regenerate pruned derivatives if necessary and guard against another intervening edit.

### Nightly job

Provide a visible schedule named **Find missing artwork** with Run now, Pause, Resume, cancellation and last-run summary. Install one idempotent nightly schedule and respect operator changes, including pauses. Proposed default is 03:00 server-configured local time. If the scheduler only supports interval milliseconds, use its existing mechanism with a persisted local-date guard and due calculation for wall-clock scheduling. Define timezone, missed-run coalescing and daylight-saving behavior. Never start a second sweep while the previous one is active.

1. Select active non-system Artists and active Releases with no non-retired primary, matching the current missing-artwork reports. Additional photos or a logo do not satisfy this test. Existing small or unpopular images are outside the nightly job. A registered primary with unreadable backing storage is an integrity problem. Report it separately and avoid mass replacement during a storage outage.
2. Use indexed keyset paging, bounded batches and a resumable cursor for each owner kind. Reserve capacity for both kinds and prioritize interactive work without starving automatic work. Avoid loading the entire catalog, probing every file or restarting at the same unmatched owner each night.
3. Suggested initial settings are pages of 100, a combined 1,000 eligible owners per night, a two-hour discovery window and two concurrent remote lookups subject to stricter per-provider limits. Count all requests against service budgets. Show the remaining backlog and next eligible time. Stop admitting automatic work when the budget expires and resume later.
4. Cache positive identity resolution and bounded negative results with provider, query, evidence and policy versions. For conclusive misses start with 7 days, then 30 days on repeated misses. Reconsider when relevant identity, local evidence or provider configuration changes. An explicit flag bypasses the negative cache without bypassing service limits, locks or rejections. Use a separate bounded transient retry policy with jitter. Never label a disabled provider or an outage as absence of art.
5. Retry due manual replacements independently of the missing-only sweep. A failed replacement still has a primary. Keep unresolved incorrect-image requests visible with Retry and Dismiss. Do not silently keep replacing images after a completed request.
6. Summarize scanned, eligible, queued, coalesced, filled, replaced, unchanged, needs review, deferred, skipped and failed counts by owner kind. Clearly distinguish discovery completion from outstanding child work. Include actionable provider health and a link to filtered details. Avoid per-image notification floods.

## 6. Admin API and UI

Use additive authenticated admin operations following the current API conventions. Reuse an existing operation when it provides the required guarantees. The following are proposed operations, subject to the current router and compatibility rules.

| Operation | Behavior |
| --- | --- |
| GET /api/v1/admin/artists/{id}/artwork-summary | Full-discography counts and Artist primary status independent of visible pagination. |
| POST /api/v1/admin/artwork-searches | Submit explicit primary targets with expected IDs/revisions, specific additional image targets, or one Artist-scoped all-missing request. Return 202 and a durable receipt. |
| GET /api/v1/admin/artwork-searches/{id} | Batch progress, counts, cursor-paged results, safe reason codes, timestamps and next retry. |
| POST /api/v1/admin/artwork-searches/{id}/cancel | Cancel outstanding work for that batch. Already completed selections remain intact. |
| POST /api/v1/admin/artworks/{ownerKind}/{ownerId}/restore | Restore a retained, authorized revision conditionally and audit the change. |

Implement a discriminated request schema. Reject mixed scopes, arbitrary URLs, client-provided file paths, unsupported owners, implicit replacement without an expected image and excessive explicit lists. Use UUID public IDs. For Artist-scoped selections verify membership on the server. Distinguish duplicate, stale and unauthorized targets. Protect reads and writes with the existing catalog and operations capabilities and automation scopes as applicable. Enforce browser session, origin and CSRF rules. Do not expose secrets, raw upstream responses or absolute paths.

### Artist Overview

- Show the actual current Artist portrait and a separate logo/gallery area. Provide **Find Artist image** or **Find replacement** next to it. Surface pending status, reason and last result.
- Keep the existing Releases grid and list. Add accessible selection controls on the cover tiles and table rows. Keep normal navigation intact. Store selection by stable Release ID and observed primary revision across pages, sorting and view changes. Reset on Artist changes. Show the total selected count, hidden selections, Select this page and Clear selection.
- Add **Find images for selected (N)** with a concise confirmation showing missing, existing, manually supplied and locked counts. For example, “Find 2 missing covers and replace 5 existing covers? Current images stay visible until a replacement is ready.” Allow an optional replacement reason. Skip stale selections and show exactly which ones changed.
- Add **Find all missing covers (N)** using the server count. It works even if the current page has zero missing covers. Explain that it includes the entire discography. A zero count disables the action. An unavailable count is unknown, never zero. The missing filter must page over the whole missing subset.
- If multiple Artist gallery photographs are displayed, allow explicit selection of those images for replacement as well. Target each additional image by its own ID and revision, preserve its purpose and role, and require distinct replacements. Serialize work for the same Artist. Never change the primary as a side effect of replacing a gallery photo. Restrict uncertain legacy image types to manual review. Keep this selection separate from the Release grid.

### Release detail and shared artwork pages

Expose Find cover, Find replacement, current status, original dimensions, provenance, prior revisions and restore. Preserve existing Upload and Fetch URL actions. Give unambiguous labels to Incorrect, Poor quality and Different image. Link Needs review to relevant evidence, manual selection or correction, and Retry. Support manual recovery even when every external provider is disabled. Use authorized same-origin thumbnails only.

Update affected views after completion through existing job events or bounded polling. Invalidate affected thumbnails, detail, missing counts and report caches using the new artwork revision. Keep pending work visible across navigation and reload. Support keyboard selection, clear focus states, light/dark themes, mobile layouts and accessible announcements.


## 7. Verification and delivery

Implement the complete workflow in testable increments. Start with characterization tests for current behavior. Then add shared discovery policy and safe conditional publication, real provider adapters with deterministic fixtures, durable work and scheduling, and finally the contract and UI. Run end-to-end tests before declaring completion.

| Test case | Required observation |
| --- | --- |
| Release folder with cover.jpg, band.jpg and logo.png | Correct Release front, Artist photo and separate logo. Zero remote calls. |
| Only logo.jpg plus embedded Release front | The cover is filled. The Artist still qualifies for a portrait search. |
| Corrupt cover.jpg, valid FRONT.JPG, numbered band photos and legacy extras | Successful next candidate, stable ordering and preserved distinct additional images. |
| Every Track fails, no Release report, trusted sidecar identifies both existing owners | Serve both missing images after ingest with zero new Tracks, Artists or Releases. Repeat with one ambiguous owner and confirm the other still succeeds. Replay produces no duplicate revisions or false processing receipt. |
| Same Artist in ten concurrent imports | At most one active portrait lookup. Late local attachment makes remote publication a no-op. |
| First provider returns a back cover, then 2000 × 400, then a usable 900 × 900 front | Select the third item. Assert zero requests to subsequent providers. |
| First provider has a large wrong match, second has the right cover, third has higher resolution | Reject the first, use the second, never call the third. Repeat with both dimensions exactly at threshold and one pixel below. |
| Similar Artist names, conflicting accepted IDs, studio vs live and multiple editions | No cross-owner publication or false high-confidence match. Distinguish conflicts from no results. |
| Incorrect image appears locally and re-encoded on a second provider | Skip both. A new correct image can win. An exhaustive miss preserves the original. |
| Poor-quality source has a verified higher-detail version | Permit the upgrade. Reject an enlarged low-detail copy or require review. |
| 61 Releases, 25 per page, missing only on pages two and three | First page shows the global count. All-missing queues precisely the eligible set, including credited Releases once. Existing covers remain untouched. |
| Select seven across pages with two missing and five existing | Correct counts, exactly seven distinct intents, grid/list synchronization and per-item results. Replayed submission creates no extra work. |
| Primary followed by 30 current gallery rows | Correct primary is shown and flagged. Selected gallery replacements never retire the primary or unselected rows. |
| Manual upload, owner merge, new lock, cancellation or lease expiry during download | No stale overwrite. Verify from PostgreSQL and actual returned image bytes. |
| Worker crash, restart and duplicate delivery | Resume safely with no duplicate revision or orphaned active lease. Restore works after derivative pruning. |
| 404, timeout, invalid credential, 429, 503, circuit open, malformed metadata and bad image bytes | Correct fallthrough, bounded retries, redacted diagnostics and differentiated outcomes. |
| Approved archive redirect vs manual URL redirect | Approved adapter chain succeeds. Manual redirects and unsafe destinations remain denied. |
| Inbound cleanup already completed | Nightly run uses retained evidence and configured providers. No stale-path dependence or full library scan. |
| Two overlapping schedules, restart, missed run, clock change and paused schedule | One logical sweep per due date. Pause persists. Fair resumption with no owner starvation. |
| Unauthorized request, wrong owner, stale revision, read-only account, cross-origin mutation | No unauthorized work or unintended change. |
| Large synthetic catalog | Exercise at least 50,000 Artists and 100,000 Releases with realistic missing fractions and credits. Capture query plans, request counts, memory, queue depth, resume behavior and effect on concurrent ingestion. |

Use simulated providers and time in CI. Exercise real PostgreSQL, storage, decoding and derivative creation in disposable integration tests. Run Admin UI component tests and browser workflows. If authorized credentials and provider access exist, separately qualify a small representative set of real matches, including obscure Artists, compilations and look-alikes. Report reviewed correct matches, wrong matches, unresolved items and rejection reasons per provider. Keep live coverage and fixture coverage separate. Do not report a match rate without reviewed ground truth.

### Repository completion checklist

- Update the authoritative API contract, re-vendor it and regenerate consumers following repository policy. Keep existing v1 operations compatible. Use the applicable ADR and classify additions through the current release process.
- Add configuration examples and operator documentation for provider credentials, order, quality thresholds, limits, privacy, nightly scheduling, error recovery, cancellation, exclusions, manual replacement and rollback. Update Admin UI help, relevant website documentation and the project status.
- Update root and API Unreleased changelogs. Update CLI changelog if CLI behavior changes. Do not invent release numbers or dates.
- Run the applicable component gates, `make contracts`, `make contracts-check`, `make versions`, `make check` and the strict CI gate where supported. Report literal results and all skipped coverage. Verify a fresh installation and upgrade from the previous schema, then exercise schedule installation twice.
- Return a concise implementation report with changed files, governing decisions, migration effects, effective defaults, test evidence, screenshots of single and bulk actions, provider qualification limits, changelog entries and remaining issues. Do not label fixture-only integrations production-qualified.

