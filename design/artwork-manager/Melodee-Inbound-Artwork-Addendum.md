# Melodee | Classifying artwork found during ingestion

**Addendum to ART-01, ART-09 and implementation prompts 0–1**  
Use with `Melodee-Inbound-Artwork-Cases.json`. This supplements the artwork PRD and the phased prompts. Existing workflows remain in scope.

## Why local discovery needs context

A single Release can arrive with a front cover, two thumbnails, a booklet, disc scans, a folder of mixed band photographs and logos, and per-Track verification plots. A high-resolution square file might be the disc itself. Identify the purpose first, then decide whether that purpose is eligible to fill a missing image.

The supplied agent report describes 302 files at the start and 296 later in a changing inbound folder. Its approximate headings sum to 265. Some rows span several filenames and contain estimated counts. These are examples for regression coverage. The report does not establish the actual contents of every image, the cause of the count changes, or a reliable prevalence estimate. The accompanying cases use synthetic dimensions, paths and outcomes. No actual media was inspected.

## The decision Melodee should record

Record each candidate's eligible owner, purpose, decision and reason independently. The same basename can produce different decisions.

| Relative input | Interpretation | Effect on missing images |
| --- | --- | --- |
| `Front.jpg` | Conventional Release front | Eligible after validation |
| `Inlay Front.png` or `Booklet/Front.jpg` | Front of an insert or booklet | Additional Release artwork only |
| `Band & Logo/01.jpg` | Artist-related file, exact purpose uncertain | Keep as unresolved evidence for the unique Artist. Never choose a portrait by page number. |
| `Cover/01.jpg` | Release-related scan of unknown kind | Keep unresolved. First in sort order is insufficient. |
| `Kinks Scans/01.jpg` | Member of a scan set | Additional Release artwork only |
| `01.jpg` | No purpose evidence | Leave unresolved |
| `Tau Spectrum/Cover.jpg` | Inside a verification output directory | Exclude from artwork |
| `Other Release/cover.jpg` | Belongs to another discovered Release | Reject for this owner |

### Apply rules in this order

1. **Establish scope and stability.** Use the ingestion engine's discovered Release boundaries and approved cover roots. Retain direct-child restrictions on shared ancestors. Bound recognized child folders within the current Release. Do not follow symlinks, traverse sibling Releases, ingest hidden or consumed trees, or accept an out-of-root path. Verify identity before and after reading. When a file changes or disappears, record a transient local outcome, let the normal stabilization process retry, and continue independent work. Avoid permanently negative-caching an unstable source.
2. **Identify technical and provenance artifacts.** Exclude distinctive, anchored forms such as `*.flac.Spectrogram.png`, auCDtect, spek and documented Tau output combinations. Never block ordinary words like “Tracks”, “Frequency” or “Spectrum” globally. Narrowly recognize reported source stickers. If the actual Release title collides with a sticker name, record ambiguity. Technical images do not establish audio authenticity.
3. **Apply specific packaging evidence before generic front matching.** Back, rear, media sides, labels, matrix, inlay, inside, digipack, booklet, insert and scan sets belong to additional imagery when the Release is certain. Preserve page order with natural numeric sorting within each set, original proportions and original resolution within existing limits. Keep unknown vendor codes such as `.a`, `.a-a1`, `.ks.1` and `Card 01` unresolved until there is stronger evidence. A generic “contains front” rule cannot determine primary eligibility.
4. **Resolve Artist ownership separately.** Recognize established `artist`, `band`, numbered band and logo conventions. In a mixed `Band & Logo` directory, explicit filenames can identify purpose. Numeric names alone cannot distinguish a transparent logo from a group photograph. Alpha is a clue, never proof. Never assign ambiguous images to all contributors or the reserved Various Artists identity. Preserve original logo transparency. An uncertain image cannot prevent a search for a portrait.
5. **Allow named Release covers conservatively.** Compare whole normalized stems to verified Release title, main Artist plus title, or title with an explicit cover suffix. Normalize Unicode, case, apostrophe variants and separator whitespace for comparison only. Preserve original paths and meaningful edition, live and series tokens. Prefer exact matching over partial or fuzzy matches. A conflicting Artist prefix is a veto. Never treat the only image in a directory as a front solely because it is there.
6. **Validate and select.** For eligible images enforce decoded dimensions on both axes, actual file type, orientation, byte and pixel limits. Retain existing root precedence. Within the same root prefer qualifying conventional fronts in established order, then confident title matches. Prefer verified embedded front art over thumbnail variants. Proposed last local fallback is a qualifying `Cover_min.jpg` or `mini-front.jpg` only if better local fronts are absent. Reject below-floor thumbnails. File size alone is insufficient. A companion header is never a front by default.
7. **Preserve local results and request missing work.** Select a maximum of one primary per eligible owner. Keep useful distinct extras as allowed by storage policy. Deduplicate exact bytes without losing ownership references. Do not store another full original just because a thumbnail has a second filename. Give primary candidates their own bounded budget so dozens of scans or technical files cannot crowd them out. Apply owner-level locking and recheck existing primaries. Queue the remaining eligible missing owners through the existing plan. Never replace a manual primary because a local candidate was found.

## ART-09 · Recover artwork from rejected or unusable media

Track quality controls which audio Melodee keeps. Local artwork has its own acceptance decision. When a discovered Release directory contains unusable audio, still look for a valid missing cover, Artist photo and eligible additional artwork. Do this during the original ingestion attempt, while the files are available. A nightly remote search cannot recover an original that has disappeared.

For example, suppose Melodee already has Winger and the Release Pull, both missing artwork. A second copy arrives with unplayable audio, a verified sidecar identifying those owners, `Cover.jpg` and `Band.jpg`. The expected result is zero accepted Tracks, one new Release cover and one new Artist photo. If the Release cannot be identified but Winger is verified, attach the photo alone.

- Capture owner evidence and local candidates after safe root discovery and before an audio-only early return or movement. Inspect embedded fronts only when safely extractable. A failed media probe must not prevent reading separate image files.
- Reuse the normal resolved owner when proven. Without one, query existing active owners independently, using accepted identifiers, trusted sidecar metadata, surviving tags and other corroborated catalog facts. A folder name is a clue. A rejected identity or ambiguous match cannot authorize a write. Preserve local evidence for review under the existing retention rules.
- Apply the normal purpose, quality, digest, storage and lock checks. Publish missing primaries independently of an audio rollback. Recheck for a concurrent manual selection. Continue the other owner if one image is corrupt, already present, locked or ambiguous. Keep distinct additional artwork under the existing gallery rules.
- Preserve the audio's original rejection, duplicate, review or failure outcome. Keep audio counters, watcher success, processing receipts and consumption policy independent of artwork success. Persist separate diagnostic results for Artist and Release. Replaying the same source must create zero extra revisions. Treat cancellation, unsafe storage and changed sources according to normal fencing and retry policy.

### Integration cases

Run every entry in `audio_outcome_scenarios` through manual and automatic ingestion using disposable resources. Compare against a control with the same audio and no images. `audio_case` describes the fixture. `catalog_match` describes available evidence to reproduce through real metadata and lookup paths. Never inject a pre-resolved owner just to pass a test. Use a trusted sidecar or equivalent for the no-report cases. Source paths beginning with @ designate fixture state.

Check the primary sources, new primary counts across all attempts, additional-image purposes when specified, and unchanged audio disposition. Existing and concurrent manual selections do not count as recovered images. Inspect actual stored derivatives, reporting, open reviews, source availability and cleanup eligibility. An artwork-only result must never by itself authorize consumption. In a repeated attempt, retain the first successful image and verify no duplicate side effects.

## Retention and cleanup

**Artwork classification does not grant deletion permission.** Exclusion means no artwork import, derivative generation or promotion. It changes no existing retention or cleanup authority. Do not add a broad image-extension cleanup exemption. Honor the receipt, digest and recovery rules for any source the janitor might reclaim.

For safely attributable ambiguous art, retain the original under the supported bounded additional-image policy with unknown purpose and no automatic promotion, or explicitly record the unresolved disposition and preserve the source under existing review policy. Do not create an unbounded archive of every image or a separate review ticket per booklet page. Aggregate uncertain items per Release, provide a count and allow inspection. Defer a broad archival or gallery-management feature if the repository does not support it. A corrupt image or an optional image capture failure must not invalidate successfully committed audio. Never claim an unverified image was safely captured.

## Coding-agent instructions

### Add to Prompt 0

Trace the actual filename matchers, nested-directory traversal, local ordering, embedded fallback, original storage, current-primary reads, receipts, janitor and report predicates at the checked-out revision. Find any substring matches for “artist” or “front” and distinguish primary from additional paths. Check whether a shared ancestor or another Release can contribute an image. Evaluate representative cases in the supplied JSON against current behavior. Mark confirmed, inferred and untested results separately. Do not rescan the live drop.

Report the current retention policy and storage cost of handling additional scans. Identify where a purpose can be recorded without changing the public meaning of primary and additional. Explain how an unresolved image remains recoverable after normal cleanup. Record any change that requires an ADR. Keep this run read-only.

### Add to Prompt 1

Implement the agreed rules in one deterministic classifier used by local attachment and inventory. Separate classification from I/O and publication. Use existing safe storage and lifecycle code. Preserve established legacy conventions. Include explicit cases for numbered mixed folders, multilingual titles, packaging, technical images and changing files. Maintain independent scan and attachment bounds. Provide structured reason codes suitable for existing diagnostics and aggregate per-Release counts. Avoid logging absolute source paths.

Run the cases as table-driven tests. Run the folder scenarios in original, reversed and randomized enumeration order. Test actual decoding and file races separately with disposable files. Add a generated stress case in which hundreds of scans and plot images precede a valid front. Verify bounded memory and correct primary selection. Verify receipt and cleanup behavior with saved, rejected, unresolved and vanished images. Document any intentional policy variance by case ID. Do not silently change expected outcomes to match current behavior.

### Verify again in Prompts 3 and 6

Use the missing-owner sets and ART-09 outcomes as inputs to the post-ingest queue and nightly selector. Prove that a logo, a booklet or an unresolved image cannot suppress a legitimate fill. Check that a satisfied owner makes no remote call. Prove the workflow still works after the original drop is consumed. A deferred unstable owner must be reconsidered after stabilization.

## Using the test vectors

The JSON contains **140 single-file decisions** and **15 complete folder scenarios** and **16 audio-outcome integration scenarios**. It is an expected-outcome dataset for implementation, not an execution report.

- Each case includes a relative path, synthetic context and an expected owner category, purpose and decision. Null owner means no safe attribution. A known owner with an unresolved purpose is still ineligible for a primary. The dimensions describe the decoded original. `read` simulates a file or boundary condition. Never resolve a traversal test path against the host filesystem.
- `candidate` can participate in primary selection. `fallback` is eligible only after the better local choices fail. `additional` can be retained under existing limits. `unresolved` requires stronger evidence. `exclude` is outside artwork acquisition. `reject` fails scope or validation. `retry` means local discovery was interrupted.
- Scenarios inherit the top-level defaults. Per-path read and dimension maps override defaults. Artist and Release names are synthetic unless specified. `@existing` and `@embedded_front` name pre-existing and embedded sources. `needs_fill` is an unordered set of eligible owners that still need work. It does not mandate immediate network access. A system or ambiguous Artist is ineligible. A temporarily unstable owner listed in `expect_retry` is deferred. Additional-image assertions are minimum required inclusions.
- Reuse purpose names already established by the repository. Map test vocabulary in a test adapter. Do not create a production enum or a database migration for every test label.
