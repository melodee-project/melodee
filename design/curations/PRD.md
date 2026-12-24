# Product requirements

## Objective

Help a collector see how a personal library compares with published or personal selections, identify the most valuable gaps, and discover recognition attached to a Release. A collector should be able to start with a URL and end with a short, explainable, deduplicated shopping or research list.

A Curation is an ordered selection. Order can express merit, chronology, alphabet or the curator's own sequence. Acclaim measures recognition in the chosen corpus. Accolades summarize evidence such as three first places. Keep all three independent of plays, favorites, user ratings, library availability and Melodee Quality Score.

## People and access

- An administrator (`admin_catalog`) adds sources, reviews imports, corrects matches, mutates shared Wanted or Ignored preferences and chooses collection rules.
- A collector with authorized administrative read access (`admin_reports` or `admin_catalog`) explores recognition and exports gaps. Mutating shared Wanted or Ignored preferences requires `admin_catalog` write authority.
- The API and its workers reconcile changes, process refreshes and keep historical facts. The CLI provides repeatable API workflows.
- V1 targets one shared collection per instance. A personal Curation is a source classification. Private per-listener collections and public publication require separate permissions and product work.

## Required outcomes

Each ID has evidence in [Acceptance](ACCEPTANCE.md). **Core** is the first usable end-to-end feature. **Extended** completes the planned administrative feature. **Future** identifies separate expansion work. A Core milestone alone does not cover the entire package.

| ID | Stage | Required behavior |
|---|---|---|
| CUR-01 | Core | Create manually or from single-page public HTTPS URL (static HTML and declarative source templates), clipboard or file (CSV/TSV/JSON). Show extraction evidence and editable preview before first publication. |
| CUR-02 | Core | Preserve source, curator, scope, criteria, dates, rank semantics, ordering, tiers, editions, exclusions and original entries. |
| CUR-03 | Core | View Curation detail with art, progress, per-entry ranks, Acclaim, availability, Wanted, grid/list, search, rank filters and export. |
| CUR-04 | Core | Resolve distinct reference Releases (1-to-1 per entry) independently of holdings. Keep unknown, combined multi-album and ambiguous matches reviewable. Support reference merge and preserve manual decisions. |
| CUR-05 | Core | Combine Missing with Top N and any selected Curations. Deliver one consolidated result and exact four-column export. |
| CUR-06 | Core | Produce deterministic global and selected Acclaim rankings, Top 10, explanations and count-based Accolades for owned and missing Releases. |
| CUR-07 | Core | Give each confirmed membership a distinct Release-detail card with a deep link. Support dozens of cards and missing references. |
| CUR-08 | Core | Reconcile automatically after ingestion, corrections, merges, deletion or loss of availability. Rebuild after missed events. |
| CUR-09 | Core | Support shared Wanted, Ignored and fulfillment history, separate from matching. Show actual and adjusted completion. |
| CUR-10 | Core | Expose accessible, sortable, filterable, paginated reports, complete exports, stable navigation and API/CLI parity for core workflows. |
| CUR-11 | Core | Import safely, authorize server-side, audit mutations, handle conflicts, retry safely, observe operations and protect existing library behavior. |
| CUR-12 | Core | Support manual refresh, diff, active-edition switch, archive, restore and historical inspection without multiplying scores. |
| CUR-13 | Extended | Add multi-page pagination crawling, scheduled checks, trusted refresh rules, reusable source templates, change notifications and source management in depth. |
| CUR-14 | Extended | Add progress history, comparisons, overlap, acquisition planning, secondary analytics, saved views and optional calculated distinctions. |
| CUR-15 | Extended | Add 1-to-many combined-entry splitting, post-merge reference splitting, multi-format convenience imports (Markdown/XLSX), portable exchange extensions, configurable qualification policies and operator tuning. |
| CUR-16 | Future | Explore optional model assistance, Artist and Track Curations, personal visibility, listener discovery, sharing and playlist generation. |

## Product scenarios

**A yearly sales chart.** Capture the market, year measured, publisher and ranking basis. A 1979 Release can be in the 1980 sales chart. Filtering by chart period and filtering by original Release year must give different results when applicable. The collector filters to the published top ten, sees six available and four missing, bookmarks two and exports all four.

**Two publishers, one Release.** The same unowned album appears with alternate punctuation or an accepted alternate name. Once resolved it has one reference, two memberships, two contributions if eligible and a single Missing row. Acquiring it closes both gaps. Its score stays the same.

**A publisher revises the list.** Preview entrants, departures, moves and changed titles. A failed scrape leaves the active edition intact. Switching editions updates affected memberships and progress together. Past editions remain inspectable.

**A collector follows an artist.** Artist detail exposes the Curations covering that Artist's Releases. Clicking through shows the matched Release and relevant positions. Related artists are discoverable without silently transferring credit or recognition.

## Product boundaries

- Do not make a Curation a playlist, physical album, Virtual Release or group of duplicate Track files. It can include unavailable music and multiple appearances of an Artist.
- Do not create empty canonical Artists or Releases, fetch recordings, change media files, alter artist credits or rewrite existing listener state to satisfy a Curation.
- Keep editorial, community, commercial, award, aggregate and personal sources separately filterable. Explain the bias of the selected corpus.
- Do not require an external AI service, provider credential, MusicBrainz mirror or browser extension for core workflows.
- Retain every import row or explicit diagnostic. Avoid silently reporting damaged imports as complete.

## Measures of success

All Core acceptance scenarios must be reproducible on a disposable instance. The four-gap and three-first-place examples must match across UI, API and CLI. Measure verified match precision, unresolved proportion, auto-match reversals, import error rate, event-to-visibility delay and report latency. Report sample sizes and source mix. Low unresolved counts alone are insufficient evidence of correctness.
