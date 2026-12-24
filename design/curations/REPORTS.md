# Reports and discovery

## The consolidated Missing Releases report

The primary output is **one row per distinct reference Release**. An album that appears in five Curations needs one acquisition decision. Include missing Artists even if they have no local catalog ID. Do not join through playable Releases as a prerequisite.

1. Resolve the visible active Curations, selected sources, classification, period and tags. Select edition targets by original published rank or named tier before grouping. Tracking-only Curations are included by default.
2. Keep confirmed Missing requirements. Exclude ignored and policy-excluded acquisition candidates by default. Return their counts and allow inclusion. Never put unverified identity conflicts into this list. Offer separate Partial, Unavailable and Match Review views.
3. Group on stable reference identity after redirects. Count distinct qualifying Curation IDs. This is **CurationCount**. An album with two unmet entries in one Curation contributes one. Keep total active appearances, independent of missing state, as a separate optional column. Filter minimum CurationCount after grouping.
4. Display the preferred Artist credit, Release title and verified original year, which can be null. Expose the raw source variants on expansion. Add best eligible source rank, Acclaim, Wanted, Artist already present and separate edition-specific requirements.
5. Default sort is CurationCount descending, Acclaim descending, Artist, Release, known year then stable ID. Stable secondary keys apply to every sort. A count opens the exact contributing Curations, source positions, rank or tier, ownership reason and contribution. Export the complete filtered result using the same snapshot.

### Compact export contract

```csv
Artist,Release,Year,CurationCount
North Window,Paper Satellites,1980,3
Glass Harbour,"Blue, Again",,2
```

The example above illustrates quoting. The [fixture output](examples/expected-missing.csv) is the test oracle. Preserve these four column names, case and order exactly. No index, totals, links, metadata preamble or additional columns. Use UTF-8, CSV quoting, one header, decimal integer counts and a blank unknown year. JSON uses null for an unknown year. TSV and copy use identical field semantics. Keep a safe spreadsheet export mode as detailed in [Operations](OPERATIONS.md). Supply a richer optional export with IDs, sources, scores, ranks, preferences and status breakdown. Artist-only output deduplicates verified Artist identities and flags ambiguous equal labels.

## Core report surfaces

| View | Presentation and question | Interaction |
|---|---|---|
| Overview | Active Curations, distinct recognized Releases, fully satisfied references, outstanding references, pending identities, completed Curations and Wanted | Click a number to inspect exactly the same scope. Explain counts that overlap. |
| Acclaim | Ranked table and cover grid with score, scope rank, appearances, source count, best rank, year and status | Overall Top 10, selected sources, minimum support, explanation drawer and tie handling |
| Most acclaimed missing | Same metrics with the missing filter applied before limiting | Bookmark, inspect overlaps, export and see global rank |
| Most frequently curated | Distinct active appearances with publisher and best position | Include tracking-only membership, distinguish from scoring counts |
| Curation completion | Compact bars with available/total, gaps by state and eligible completion | Order by remaining count. Jump to exact gaps, Top 10 or nearly complete. |
| Missing Releases and Wanted | Consolidated table, optional cover grid and multi-select | Export, show gaps by Artist, inspect affected lists, change preference |
| Match Review | Queue by error, confidence, Source, age and count affected | Compare evidence, decide and inspect consequences |

For source coverage, show **fully satisfied** when all active requirements for the reference are available. All other identified references count once as outstanding. Within outstanding, distinguish mixed, missing, partial and unavailable. Pending identities have a separate target count. Report weighted entry completion as total available targets / total targets. Keep this separate from mean percentage per Curation and unique-reference coverage.

## Extended exploration

| Report | Metric and visual |
|---|---|
| Missing Artists | Distinct confirmed artist identities without a canonical Artist match, missing Release count and best Acclaim. Keep uncertain artist mappings separate. |
| By Artist | Distinct credited Releases, total, mean and peak Release Acclaim. Group by confirmed main Artist by default. Label compilation and collaboration handling. |
| Decade and genre | Selectable heatmap or bars with count, median score and ownership. Use original year, separate unknowns, disclose multiple genre membership. |
| Overlap | Pairwise intersection and union of confirmed references. Show Jaccard similarity, shared and unique counts, drill either set. Empty union is undefined. |
| Source analysis | Distinct Curations, contributing memberships, weight, score share and overlap warnings. Highlight aggregate provenance. |
| Progress and recent fulfillment | Daily completion and newly satisfied Releases with links. Separate acquisitions from edition, mapping and rule changes. Use historical facts only. |
| Edition changes | Compare two editions by stable identity. Show entrants, removals, ties, rank movement and completion effects. |
| Nearly complete | Sort by distinct remaining requirements and identify blocked lists requiring review. |

## Acquisition planning

Given a budget of K distinct references, return up to K eligible Missing targets. Support highest Acclaim, most covered Curations, most completions, smallest remaining gaps, new Artists, existing Artist discographies and Wanted first. Show which requirements a proposed acquisition is assumed to satisfy. Confirm edition compatibility before claiming coverage. Keep Ignored out by default.

For a proposed set, count the union of affected lists once and simulate all new target states together. A completion requires every eligible remaining gap and no blocking review. Report distinct lists advanced, lists completed, newly satisfied targets and new Artists. Recompute marginal benefit after each selection, considering bundles that close a list. Use deterministic ties by Acclaim then ID. Label heuristic results as recommendations. Never promise a mathematical optimum without proof. Saving a plan changes no holdings or media.

## Shared controls

- Make scope explicit. Separate **score using these Curations** from **filter these results**. Keep overall versus selected scoring and original rank versus Acclaim rank visually distinct.
- Provide text search, year/decade, chart period, genre, geography, Source, classification, Curation, best rank, minimum appearances/publishers, score range, Artist present, state and preference as applicable. Combine different dimensions with AND and values within a dimension with OR. Show active filters and counts. Handle nulls explicitly.
- All long tables use server filtering, ordered multi-sort, selectable columns, stable page boundaries, shareable authorized URLs and full-width display. Save per-user display choices. Extended named views store predicates and column layout, never credentials or sensitive query text in public links.
- Every chart offers labels, keyboard-equivalent table access and a drill-down retaining filters. Prefer legible small multiples over stacked decorative widgets. A chart, table and export must reconcile at the same snapshot. Expired snapshots prompt refresh. Do not silently combine generations.
