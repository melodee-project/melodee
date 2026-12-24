# Admin UI and interaction specification

## Curation detail

![Approved light Curation detail with the rank table and completion summary](mockups/curation-detail-light.png)

The mockup is the primary visual reference, sized for desktop. Reuse the running Admin UI shell (`admin-ui/src/app/AppShell.tsx` and `navigation.ts`), Mantine components, Operations tokens, typography, icons, spacing and approved seven-bar mark from `graphics/`. The supplied raster is a design reference: preserve all existing live top tabs (`Dashboard`, `Library`, `Ingest`, `Devices`, `API`, `Reports`, `Settings`) and sidebar groups (`Storage`, `API & Integrations`, etc.), and format runtime Acclaim scores to **two decimal places** (`982.40`, per [Acclaim](ACCLAIM.md)) rather than the mockup's illustrative one-decimal values. Render every control, label and data element from the application. Never package the raster as runtime UI.

### Anatomy and click behavior

| Region | Interaction and information |
|---|---|
| Navigation | Expose Curation in the existing Admin UI navigation without removing `API` or `Storage`. Add `Curation` as an eighth top tab only if `npm --prefix admin-ui run test:overflow` passes across `768px`–`1440px` and `200%` zoom; otherwise keep the seven top tabs intact and mount the `Curation` group in the sidebar under `Library`. Highlight Curations when viewing a specific selection. Breadcrumb returns to the prior list state. |
| Actions | Export opens a scope and format picker. Edit opens a revision-checked draft. Overflow includes refresh preview, edition history, weight, archive and restore when authorized. |
| Artwork | Prefer a curator override, otherwise a stable four-image collage of distinct available covers in source order. Fill gaps with neutral Melodee artwork. Preserve geometry while covers load. |
| Identity | Title, exact Source link, curator, publication or update date with correct label, classification, ordering, genre, scope and weight. Allow wrapping. Offer criteria, exclusions, last successful check and edition in Details. |
| Completion | Ring and adjacent counts always describe the full displayed edition. Show actual completion by default. Show eligible numerator and denominator on adjustment. Reveal Partial, Unavailable and review counts when nonzero. |
| Tabs | All releases, In library, Missing and Wanted. Show applicable counts. Additional nonzero states must be reachable. Wanted overlaps Missing. Counts are never added together as disjoint groups. |
| Toolbar | Search artist and title. All ranks, Top 10, 25, 50, 100, custom cutoff and named tiers. Filters include year, genre, status, preference, Acclaim and review state. Provide visible removable chips and Clear all. |
| Table | Rank, cover, Release, Artist, original Year, Library status, global Acclaim and Wanted. Add optional source position, Curation count, source year, contribution and match confidence. Sort active headers with direction and accessible announcement. |
| Grid | Cover-led cards display the same rank, title, Artist, year, state, Acclaim and bookmark. Preserve all filters, sort and location across view changes. |
| Footer | Server result range, filtered total, page controls, page size and current scope. Reset page on filter change. Choose page size for viewport density. The eight image rows illustrate one viewport. |

### Interaction rules

1. Open at the active edition in source order. Ranked lists default to ascending published rank, source position breaks ties. Show restrained gold, silver and bronze markers for actual ranks 1–3, always with numerals. An unranked list displays order or year and a Featured or tier label. Never medal the first three chronological entries.
2. Apply search, rank, tier and other non-tab predicates first. Recount each tab over that set. The selected tab then restricts visible rows. Show “4 missing in the top 10” even when the full-list ring reads 87%. For rank ties say how many entries qualify.
3. Click a Release to open its canonical detail or a reference detail with matching controls. Artist links require an actual identity. Acclaim opens a contribution drawer. The bookmark toggles shared Wanted. Reversing Ignored requires explicit confirmation. Disabled actions explain why.
4. Rank filters refer to original positions even when results are sorted by year, global score or Artist. Preserve unknown years as an em dash. Place nulls last. Do not renumber after filtering.
5. Deep links select edition and entry by stable public IDs. Return restores search, filters, scroll, page and focus. For a hidden target offer to reveal the item and restore the prior filters afterward. A removed entry offers historical context.
6. Export clearly distinguishes current filtered results, all entries and consolidated missing. Display row count, format and whether unresolved or ignored items are included.
7. In historical view show the edition date, rank and an explicit label for current holdings versus recorded completion. Disable mutations to historical entries. Restoring an edition requires a reviewed diff.

## Release detail and reference detail

Place **Acclaim** next to other Release metadata, followed by **Featured in N Curations**. Show total score, global rank, appearances, independent publisher count where known, Top 10 and first places. Make every number explainable. Distinguish distinct Sources from verified independent provenance. Display count-based Accolades as compact text with optional icons.

**One card per distinct active Curation** is a first-class requirement. For an illustrative ranked entry, emphasize **#4 of 100**, then the Curation title, publisher and edition, followed by “+55.00 Acclaim” and “87 of 100 in library”. Include a square thumbnail, source link and full-card navigation to the exact entry. Keep external-link and card actions individually keyboard accessible. Show excluded or tracking-only membership with a reason. Use “Featured” or the named tier where no rank exists. For a tie say “Tied #4”. Show the denominator only when known and authoritative.

- Desktop uses a responsive grid of up to three cards per row. Initially expose nine for a large set. “View all 37” must retrieve the remaining 28 without duplication or losing focus. Offer compact table view, title search, source/classification filters, and sort by best placement, contribution, title, source and publication date. Default to ascending known ranks, then named tiers, then unranked, with stable title and ID ordering.
- Show historical editions on demand. Exclude them from active counts. Zero memberships yields one short empty state. An unscored Release must never display rank zero.
- Missing reference detail adds Wanted, Ignore, review match, matching evidence and fulfillment history. On confirmed acquisition the current canonical Release inherits the visible cards through its link. Artist detail groups memberships by Release. Release browse/search can optionally expose Acclaim and count.

## Other journeys

| View | Main requirements |
|---|---|
| Overview | Total Curations, coverage, gaps, near completion, recent fulfillment and links to prefiltered reports. |
| Curations | Searchable table/grid of art, title, Source, type, dates, completion, counts and refresh state. Create, duplicate as draft, import and archive. |
| Import | Choose URL, file, paste or manual. Inspect extracted metadata and rows side by side with source evidence. Edit ordering, rank, mapping and exclusions. Show issue counts, diff and publication summary. |
| Sources and editions | Manage origin, templates, schedule, weight, aggregate declaration, exclusions, previews, revision history and failure diagnostics. |
| Match Review | Source evidence beside candidate Artist, Release, year, identifiers, edition and conflict reasons. Confirm, reject candidate, create reference, defer, correct or undo. Preview affected lists before bulk actions. |
| Missing and Wanted | Default consolidated rows, Curation count drill-down, multi-select, preview preference changes and exact export. |
| Acclaim and reports | Visible scope control and as-of time. Top N, filters, saved views, charts with equivalent data tables and direct links to evidence. |
| Settings | Ownership rules, default weighting, refresh controls and permitted capabilities. Preview impact before applying score or policy changes. |

## States and accessibility

Use Operations Light and Dark, theme-aware contrast, 28 px heading, 16 px panel titles, 13–14 px body/table and tabular numbers. Reflow actions, wrap long Unicode titles and collapse side navigation at narrow widths. At 390 px use stacked summary, filter sheet and compact rows retaining rank, Release, Artist and status. Check 768 px, 1440 px and 200% zoom. Avoid page-level horizontal scrolling.

Provide visible focus, labeled icons, semantic table headings, keyboard sortable buttons, tab navigation, dialog focus return, textual ring values and reduced-motion behavior. Announce bookmark changes, errors and updated totals. Never rely on accent color or hover alone. Preserve the prior result while refreshing. Distinguish initial loading, empty collection, no filters matched, failed fetch, stale calculation, insufficient access, missing cover and expired revision. Offer recovery without discarding unsaved review edits.
