# Import, review and refresh

## Direct URL workflow

1. Enter a URL in New Curation or the CLI. Submit it to the API. Return a job identifier immediately. No browser-side cross-origin fetch and no requirement to prepare a file first.
2. Fetch public HTTPS through a dedicated bounded policy (Core: single document with up to five revalidated redirects per `ADR-0103`; Extended `CUR-13`: multi-page pagination). Record requested and final sanitized location, retrieval time, content fingerprint, parser version, page sequence and source hints. Follow the [operations constraints](OPERATIONS.md) on every network hop.
3. Prefer a matching declarative template, structured item data, then tables, ordered lists, repeated markup and text parsing using pure-Rust static HTML/CSV crates ratified in the Import ADR (`design/ADR/README.md` §3; no headless browser or JavaScript runtime). Compare extraction candidates against expected counts and title context. Remove navigation, promotions, comments and related lists. Preserve extracted row text and evidence. Do not execute scripts.
4. Infer and preview title, publisher, curator, criteria, coverage period, market, tags, classification, ordering, ranking basis, publication and update dates, expected size, tiers and exclusions. Present uncertainty. Never turn numbering alone into a rank. Recognize artist-first and title-first formats and allow per-source field mapping.
5. Show original and parsed values, source location, diagnostics, match suggestions and confidence. Allow reorder, correction, exclusion with reason, type overrides and retry in Core (plus 1-to-many combined-entry splitting in Extended `CUR-15`). Keep source text unchanged. Revalidate the edited draft. No canonical library mutations occur.
6. Return the preview revision and digest. Applying requires explicit authority for that exact reviewed draft. Recheck active edition and source revisions. Publish a complete edition atomically. A rerun of the same content and mapping records a check with no additional contribution.
7. Offer correction or clipboard/file fallback when a site needs JavaScript, authentication or human access. Explain which part failed. Never treat an empty, blocked or truncated document as a valid replacement.

## Two source-specific acceptance targets

| Source | Required interpretation |
|---|---|
| [DigitalDreamDoor progressive metal](https://digitaldreamdoor.com/pages/best_metal-prog-alb.html) | Ranked editorial list. Extract the main 100 when the source declares 100, preserve original rank and editor, ignore unrelated links and cover repeats. Flag a combined album placement, spans of years and suspect dates for review. |
| [Dave's Music Database Top 1000+](https://davesmusicdatabase.blogspot.com/2013/02/the-dmdb-top-1000-albums-of-all-time.html) | Aggregate list presented chronologically. Preserve source sequence and Top 1000 markers within the larger selection. A numbered row such as 323 for the White Album is a display position. Its exact rank is unknown. Store the separate ranked Top 100 only if explicitly imported and flag overlap. |

These are compatibility targets, not promises about future markup. Regression tests use small locally authored structural analogues. An optional permitted live smoke test must record observed format, date and outcome. Do not commit a complete publisher list or downloaded page to the repository.

## Inputs and extraction fidelity

| Input | Expected treatment |
|---|---|
| Core CSV/TSV | UTF-8 and optional BOM, quoted separators, embedded newlines, explicit delimiter and header remapping. Report encoding errors with row numbers. |
| Core JSON | Versioned single-Curation envelope per [schema](examples/curation.schema.json). Support preview and portable normalized export. |
| Core clipboard/text and HTML | Accept pasted lines, lists, tables, text and saved static HTML. Choose delimiter and field order in preview. No remote subresource loads. |
| Core manual | Start empty, add rows, sort or set rank explicitly, validate duplicates, save drafts, activate and revise. |
| Extended | Markdown table/list, XLSX worksheet picker, reusable extraction profiles and richer import/export. Ignore formula execution, macros and external links. |

Keep names with hyphens, quoted commas, Roman numerals, Unicode and embedded years intact. Preserve unknown year as null, original title and Artist credit verbatim. A release year range or chart year cannot silently become a single original year. Preserve identical ranks, gaps, alphabetical headings and multiple discs. An explicit duplicate row remains auditable. A combined credit is not automatically a group of separate albums.

**Pagination (Extended `CUR-13`).** Core URL imports fetch a single static HTML document (handling single-page full lists such as the two acceptance targets above, with clipboard/file fallback when a publisher splits across pages). Extended `CUR-13` adds explicit next links or authorized page patterns within source policy: keep one global sequence, detect loops, overlapping rows, repeated boilerplate and missing pages. A partial fetch is reviewable as incomplete. Never publish automatically on a count discrepancy. An operator may explicitly approve a clearly labeled partial edition with documented scope and excluded rows. Disable its Acclaim by default. Do not claim full completion.

## Portable exchange

The bundled schema defines a minimum standalone Release-Curation envelope. It carries portable metadata and original entries. Require unique positive positions, positive integer ranks or null, nonempty labels, and compatible rank semantics. Chronological, alphabetical, custom and unranked examples use null rank. If custom order also has an independent ranking, preserve it in a separately declared ranking mode or require explicit mapping to ranked order. For mixed tiers, preserve the ordinal only when published. Validate the entire object and report every bad row possible within limits.

Use a portable source key plus Curation key and edition key for collision warnings. Local IDs, holdings, credentials, approved matches, private operator notes, automatic trust and access rights do not travel as authority. Imported weight and scoring preferences are suggestions requiring review. Declared source URLs are metadata until a separately authorized fetch. Preserve forward-compatible extension data or reject unsupported versions clearly. Changes to import schema must include round-trip evidence. A compact missing CSV is a report, not a lossless replacement for a Curation.

## Refresh and errors

- Maintain history of input fingerprint, source, revisions, parser, time, diagnostics, actor, decision, row counts and failures. Save the last successful result separately from the last attempt. Compare semantic rows after normalization. Cosmetic page edits should not manufacture editions.
- A diff categorizes additions, removals, rank moves, tier changes, credit/year changes, collisions, lost identities and policy changes. Carry forward verified mappings only where evidence still matches. Reordering a list must not lose Wanted or override operator corrections.
- Extended scheduled checks use the existing scheduler, conditional reads when available, per-host budgets, backoff and pause. Default to review before activation. Trusted activation is opt-in per source with explicit change limits. Any missing page, identity conflict, changed format, unexpected list size, ranking change of type or threshold breach returns to review.
- On cancellation, expiry or failure keep the prior active edition, permit safe retry and surface actionable error categories. Archive removes active contribution and preserves history. Reinstatement uses a new audited switch.
- Optional future model assistance can suggest structured extraction from bounded sanitized text only. Require configured opt-in, minimal disclosure, no tools or source-directed actions, deterministic validation and human review. A model outage cannot break manual, generic or template imports.
