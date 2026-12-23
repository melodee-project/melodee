# Melodee | Artwork discovery and replacement

**Product requirements · Draft for review · 20 December 2026**

**Outcome** — An operator can fill missing Artist portraits and Release covers, replace bad artwork individually or in bulk, and let a nightly job clear the backlog. A failed lookup never leaves an owner worse off.

**First working milestone** — On a Release with a verified MusicBrainz Release ID and no cover, click **Find cover**, leave the page, and return to a verified front cover or an actionable explanation. Upload a cover during the lookup and the upload wins. Demonstrate this before expanding the provider list.

The product scope covers the Melodee API, ingestion, worker, scheduler and Admin UI. Existing clients continue to receive artwork through their normal endpoints. Existing manual upload and URL fetch remain available. No changes to Track identity, favorites, Release membership, audio files or external players.

## 1. Operator workflows

| ID | Operator intent | Required behavior |
| --- | --- | --- |
| ART-01 | Import a Release directory | Evaluate local images for each owner independently of audio acceptance. Keep useful additional images. Queue eligible missing work after local discovery without waiting on the network. |
| ART-02 | Fill one empty image slot | Offer **Find cover** or **Find Artist image**. Show pending status and the final source, dimensions or reason for failure after navigation and reload. |
| ART-03 | Flag an existing primary | **Find replacement** records the targeted image and revision with an optional reason. Keep the current image visible until a qualified replacement succeeds. |
| ART-04 | Fix several covers from Artist Overview | Select cover tiles or rows across pages. **Find images for selected (N)** shows separate fill, replacement, manual and locked counts before confirmation. Process only confirmed IDs. |
| ART-05 | Fill a complete discography | **Find all missing covers (N)** targets the full server-side Artist discography. Existing covers, including manually selected ones, are never replaced. |
| ART-06 | Let the server repair gaps | **Find missing artwork** runs nightly for eligible Artists and Releases. Operators can preview, run, pause, resume and cancel work, and inspect results. |
| ART-07 | Inspect and reverse a change | Show previous revisions, original dimensions, provenance and rejection reasons. Restore a retained version as a new current revision with valid derivatives. |
| ART-08 | Search beyond automatic matches | **Search for alternatives** presents reviewed candidates with source, match evidence and dimensions. Only an explicit choice publishes a review-only candidate. |

**Selection rules.** Cover selection survives changing page, view and sorting within the same Artist. Show hidden selections, Select this page and Clear selection. Changing Artist clears selection. The all-missing button ignores page, active filter and checkbox state. Use the same main-Artist and explicit Release-credit membership as Artist Overview. Deduplicate shared Releases and match each using its actual identity. Explain when selecting a credited Release updates the cover seen elsewhere.

**Gallery scope.** The primary bulk workflow selects Release covers. When the Artist gallery supports multi-select, allow independent replacement of selected additional photos by image ID and revision. Keep this separate from cover selection. Preserve unselected rows and never retire the Artist primary during a gallery operation. Treat this as an extension after the core workflow.

### ART-09 · Recover valid local artwork even when zero Tracks are accepted

**Required during manual and automatic ingestion.** A Release folder can improve an existing catalog even if all audio is corrupt, unsupported, below quality requirements, a weaker duplicate, unchanged or held for review. Evaluate each valid image independently of the audio outcome. Capture eligible artwork while the source is accessible, including a safely readable embedded front when available. This requirement applies even when the audio path exits before producing a normal Release report.

| Existing catalog state | Expected outcome with a valid cover and Artist photo |
| --- | --- |
| Both owners confidently identified and missing primaries | Fill both even when zero Tracks are imported. |
| Only one primary missing | Fill that slot and leave the other primary untouched. Preserve eligible distinct additional images under the existing gallery policy. |
| Artist confirmed, Release absent or ambiguous | Attach the Artist photo alone. Do not fabricate or guess a Release. |
| Release confirmed, photo owner uncertain or a system Artist | Attach the cover alone. Do not assign the photo to contributors. |
| Neither owner established | Preserve the normal unresolved/review outcome without creating catalog entities from rejected audio. |

Use a read-only catalog lookup when the audio path supplies no owner. Consider verified sidecar evidence, readable tags, accepted identifiers, aliases and corroborating metadata under existing matching rules. A filename alone cannot resolve ownership. Evaluate locks, conflicting evidence, manual edits and image validation separately for each target.

Record the actual audio disposition and artwork results independently. An example is **0 Tracks accepted · Release cover added · Artist photo added**. An artwork-only success must never accept a bad Track, create an empty Release, clear a legitimate audio review, mark the directory fully consumed or authorize cleanup. Recovery must survive retries without duplicate revisions. An unstable source requires a bounded retry before its final disposition.

## 2. Decide what needs work

An active Artist or Release is missing artwork when it has no active primary of the required purpose. Exclude reserved system Artists and retired owners. Additional images, logos, inherited thumbnails and placeholders cannot satisfy that test. Keep existing reports, UI counts, selection queries and scheduled work consistent. Do not relabel unknown inventory status as missing.

| Situation | Decision |
| --- | --- |
| Empty primary | Fill only if still empty at publication. |
| Incorrect image | Exclude this image and visually equivalent copies for this owner and purpose, including re-encodes from other providers. Allow reversing the exclusion. |
| Poor quality | Permit a sharper copy of the same composition if the source genuinely improves. Require review when improvement is uncertain. |
| Different image or no reason | Skip the current image and visually equivalent versions for this request. Do not permanently blacklist the image. |
| Explicitly selected manual upload | Show a warning before replacement. A later upload or edit always wins. |
| Locked, merged, retired or changed target | Skip with a specific reason. Never follow a merge into another owner for replacement. |
| Unreadable storage behind a registered primary | Report a storage issue separately. Avoid bulk replacement during a mount outage. |
| Failed or uncertain lookup | Preserve the primary, surface a specific outcome and offer retry, review or manual upload. |

## 3. Choose the right image

### Local discovery

Honor existing Release roots, legacy naming, embedded pictures and bounded traversal. Recognize case-insensitive conventional names and supported extensions. Prefer a verified local front such as `cover.jpg`, `front.jpg` or `album.jpg`. Keep the existing albumart, art and folder conventions. Try the next candidate if one is invalid.

Recognize `artist.jpg`, `band.jpg` and numbered forms such as `Band 02.jpg`. Retain `logo.jpg` or `logo.png` separately as Artist logos. Preserve transparency and proportions. Never mistake a logo for a portrait or a back cover for a front. Assign a local Artist photo only when the owner is unambiguous. Never copy a compilation photo to every contributor.

Capture verified additional artwork before inbound cleanup. Later jobs can use retained originals and safe mapped local sources. Never require an old inbound directory to exist or reingest audio to repair a cover.

### Identity before resolution

Use accepted, typed external IDs and explicit operator decisions first. Keep Artist, Release, Release Group and Recording identifiers distinct. Resolve missing IDs only with corroborated evidence. An Artist name alone is insufficient. A text-only Release match needs verified Artist, matching title or approved alias, compatible classification and independent support such as year and Track sequence. If evidence conflicts or several plausible candidates remain, withhold automatic publication.

Keep Colin Hay, Colin Hay Band and Men At Work distinct even when related in search. Preserve studio versus live distinctions. A verified Release Group may supply a representative cover for a canonical Release with compatible edition evidence. Do not use it to override a known edition conflict. Virtual compilations need evidence for the compilation itself.

### Proposed provider policy

| Purpose | Ordered sources after local discovery |
| --- | --- |
| Release front | MusicBrainz Cover Art Archive by Release, then verified Release Group, fanart.tv, TheAudioDB |
| Artist photo | fanart.tv, TheAudioDB, then a verified Wikidata link to Wikimedia Commons when licensing and attribution are supported |
| Artist logo | Local first. Optional logo-specific lookups only when enabled. |
| Operator-assisted alternatives | Eligible music providers and optional Brave Image Search in review mode |

Each provider supports **Disabled**, **Automatic** or **Review required** as appropriate. Disabled means zero calls. Review-only results never publish automatically or block later automatic providers. Background work skips review-only providers by default. Interactive alternative search may query multiple enabled sources within budget. Automatic work stops at the first provider with a qualifying candidate. Try more than one candidate within that provider when needed.

Configure source order, purpose, enabled triggers, minimum match policy, independent dimensions, timeout, rate, concurrency, request/spending caps and secret references. Show effective status and sanitized health. Support a fully local deployment. External lookup requires operator configuration. A paid service with no configured allowance must incur zero spend. Do not persist restricted search results or images simply because a search returned them. Verify current provider access and permitted use before enabling an integration.

Google, Bing and Amazon integrations are outside this proposal. Optional broad web search must never be a prerequisite for missing-artwork repair.

### Proposed quality defaults

| Source | Minimum original width × height | Preferred size |
| --- | --- | --- |
| Local Artist and Release artwork | 300 × 300 | Preserve the best available local original |
| Remote Release cover | 600 × 600 | 1200 × 1200 |
| Remote Artist photo | 600 × 600 | 1000 × 1000 |

Validate both dimensions after decoding and orientation. Reject a 2000 × 400 banner against the 600 × 600 floor. Use original pixels, never upscaled output or cached thumbnails. Prefer near-square covers and usable Artist crops. Reject wrong-purpose images, corrupt bytes, known placeholders and unsafe files. A higher resolution cannot compensate for the wrong identity. Changing a minimum never authorizes an unrequested replacement.

## 4. Reliability and nightly operation

A flag is a durable work request. Recording a flag never deletes an image. Batch status survives a restart. Repeated clicks, concurrent ingestion and overlapping scheduled requests coalesce without losing per-batch results. Cancellation stops pending changes and keeps completed work. Manual replacement requests must be retryable even when the owner still has a primary.

Before committing a replacement, recheck the expected target, current lock, owner, evidence, cancellation and worker lease under the same serialization as a manual upload. Prepare all derivatives first. Store originals in managed storage and compact provenance in PostgreSQL. Keep a recoverable prior revision. Use no external calls on playback, page reads or the ingestion critical path.

| Proposed operating default | Behavior |
| --- | --- |
| 03:00 configured local time | One nightly occurrence per local date. Coalesce missed runs, honor pauses and daylight-saving changes. |
| 100 owners per page | Persist progress for each owner kind. Avoid starving Artists or Releases. |
| 1,000 owners or two hours per night | Stop admitting work at the first limit. Resume fairly on the next run. |
| Two simultaneous remote lookups | Apply stricter shared provider limits across workers. Prioritize interactive requests. |
| Retry conclusive misses after 7 days, then 30 | Relevant new evidence or an explicit request may bypass a negative cache. Remain within rate and cost limits. |
| Transient service failure | Respect provider delays, continue with other eligible providers, then defer if still unresolved. Distinguish credentials and configuration errors from no match. |

A dry run reports eligible, locked, already pending and deferred totals without contacting providers or writing artwork. Show scanned, admitted, filled, replaced, unchanged, skipped, failed and remaining counts by owner type. Separate completed enumeration from completed lookups. Expose next retry and a reason per unresolved item.

## 5. Acceptance and release decisions

| Test | Required evidence |
| --- | --- |
| A · Local ownership | A folder containing cover, band and logo produces three correct purposes and zero external lookups. A logo alone leaves the portrait eligible. |
| I · Artwork without accepted audio | Run manual and automatic ingestion against pre-existing owners. Reject every Track, including a path with no Release report. Verify two new usable primaries, zero audio changes and unchanged audio disposition. Repeat with only one match, a locked primary, an invalid image and a replay. Verify no false success receipt or consumption. |
| B · Publication safety | With 30 newer gallery rows, display the correct primary. Race a lookup with upload, lock, merge and cancellation. There are zero stale replacements. |
| C · Provider order | Reject a wrong Artist and a small candidate. Accept the next qualified front. Observe zero calls to later providers. Prove no calls when disabled. |
| D · Recovery | Reject a re-encoded wrong cover. Permit a real quality upgrade. Exhaust the search without losing an existing image. Restore an old revision after derivative pruning. |
| E · Bulk scope | For 61 Releases over 25-item pages, put every missing cover off page one. From page one, fill exactly that set. Separately select seven across pages and verify two fills and five refreshes. |
| F · Nightly safety | Run twice, restart midway, pause, cross a clock change and exhaust the budget. No duplicate publications, no replacements of existing images, and later eligible owners make progress. |
| G · Operational scale | With synthetic data at 50,000 Artists and 100,000 Releases, record query plans, backlog, throughput, peak memory and concurrent ingestion impact. Compare with an unchanged baseline. |
| H · Review and privacy | Deny unauthorized requests. Prove review-only results require a choice. Verify logs, attribution, retention and budget behavior. |

**Rollout recommendation.** Demonstrate one Release end to end, then one Artist and replacement, then bulk operations. Run the nightly preview before unattended changes. Inspect a representative sample of matches, including ambiguous names and compilations. Track wrong matches separately from coverage. If a false match appears, disable automatic use of the affected matching rule and add a regression fixture before resuming. A test double proves workflow behavior only. Report live provider qualification separately.

**Decisions still proposed** — Size thresholds, time zone and budgets, treatment of logos as additional images, optional gallery editing, and review-only web search. The initial implementation can proceed with configurable defaults and external services disabled until configured.
