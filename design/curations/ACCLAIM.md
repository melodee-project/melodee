# Acclaim and Accolades

## What the number means

Acclaim measures the recognition a Release receives in the selected collection of Curations. A lower score can reflect thinner coverage of a genre. It is neither a probability nor a percentage. Show the number of scoring Curations and Sources and expose the selected corpus. Avoid comparing totals across different corpora as if they used the same inputs.

**Proposed scoring profile v1.** Reward repeated recognition and give substantially more credit to a first place than a tenth. Absolute rank is comparable and easy to explain. It does assume that first place in a ten-item list is worth first place in a thousand-item list of equal weight. Preserve list length for analysis. Recalibrate with real sources before freezing defaults.

## Calculation

For each eligible pair of reference Release and distinct Curation, use the designated active edition. Multiply the Curation weight by the Source weight to obtain W. Both default to 1.0. Proposed bounds are 0 through 10 per factor, up to four decimal places. Reject negative, nonfinite or out-of-range inputs.

| Evidence | Points before weight |
|---|---:|
| Positive published rank r | 10 + 90 / √r |
| Confirmed unranked inclusion | 10 |
| Named tier without exact rank | 10 |
| No confirmed membership | 0 |

Apply W to the unrounded expression. Deterministic arithmetic MUST NOT use `f64::sqrt` and requires no external decimal crate or PostgreSQL `NUMERIC` binding: because $1 \le r \le 10{,}000{,}000$ is an integer and weights $W \in [0, 10]$ carry at most four decimal places ($0..=100{,}000$ scaled integers), compute $W \times (10 + 90 / \sqrt{r})$ in pure `#![forbid(unsafe_code)]` Rust via scaled integer Newton–Raphson `isqrt` with at least 28–30 significant decimal digits. Round the resulting contribution half-up to six decimal places and persist/sum as `BIGINT` micro-points (`score_micros`, $10^{-6}$ point units, e.g., `209_240_744` for `209.240744`). Rank by the exact `score_micros` sum. Display two decimal places, half up, with the full six-place decimal string available in the explanation and API contract. Do all calculation on the API. A rounded breakdown may differ from the separately rounded total by one or more cents of a point.

| Published rank | Points at W = 1 |
|---:|---:|
| 1 | 100.00 |
| 2 | 73.64 |
| 3 | 61.96 |
| 4 | 55.00 |
| 9 | 40.00 |
| 10 | 38.46 |
| 100 | 19.00 |
| 1,000 | 12.85 |

**Worked example.** Across three hypothetical publications, The Beatles (White Album) placed first in all three earns 300.00. A Release placed second in all three earns 220.92. Three ninth places earn 120.00, exceeding one first place at 100.00. Do not average by appearances. With equal positive weights and the same three contributing lists, three firsts cannot be beaten. An equal tie at first can share the lead. Additional lists may change the global leader.

### Membership and duplicate rules

1. Include active, visible, confirmed memberships in the chosen scope. Omit drafts, archives, unknown identities, rejected evidence, superseded editions, disabled contributions and zero weight from scoring. Show tracking-only membership on cards and in collection metrics.
2. Collapse repeats within a Curation to one contribution per reference. Prefer the best valid exact rank, otherwise one inclusion. Keep every source row and explain discarded repeats. A rank shared by distinct Releases awards each the stated rank. A joint multi-Release placement requires a reviewed split before each distinct reference can earn its shared rank.
3. Keep distinct-source count separate from Curation count. An optional Source weight changes points across all that publisher's Curations. Do not imply that different URLs or publishers are independent evidence.
4. Flag aggregate sources and known upstream overlaps at import. Default aggregate sources to tracking-only pending explicit weight selection. **Also guard against narrow-scope and short-list inflation:** during import preview, single-artist discography lists or micro-lists (`< 20` entries) default to `scoringSuggested: false` (tracking-only) or surface a scope-weight warning before applying $W = 1.0$ (the small worked regression fixtures in `examples/` explicitly activate with $W = 1.0$ as specified in their setup). Persist `edition_target_count` on each contribution so length-damped profiles can be previewed later without data backfill. Warn about mirrors and subsets such as a Top 100 excerpt of the same Top 1000. Map identical editions to the existing Curation. Keep independent lists from one publisher distinct when editorially separate.
5. A named tier such as Top 1000 supports a tier filter. It does not establish an exact ordinal, a first-place award or Top 10 placement. Never infer rank from DOM order, chronological numbering or an entry's year.
6. Missing, Partial, Wanted and Ignored do not modify points. Ownership changes affect filters only. A Curation with no scoring evidence yields an unranked Release rather than a fabricated position.

## Rank and scope

**Global** uses all contributing Curations visible in the authorized corpus. **Selected** recomputes contributions using a chosen subset, e.g. commercial US sales lists for 1980. Display the scope and an input-version identifier in results and exports. Precompute common global scores and calculate selected scopes on demand using the same contribution records.

Compute competition ranking by exact score descending. Equal scores share rank, for example 1, 2, 2, 4. Order peers by contributing Curation count descending, best known rank ascending with null last, then stable public reference ID ascending. Keep ties visible. Default Top 10 returns up to ten rows with explicit boundary-tie notice. Offer Include ties for all ten rank positions. A Curation's Top 10, by contrast, includes every published rank ≤10. Do not apply a row limit before aggregating.

Filter **results** by Artist, year, ownership or minimum appearances after computing scores and scope ranks. A top-ten-missing request filters before taking the ten highest eligible results and retains the scope rank. A request for missing among the global top ten takes that cohort first. Label both operations. A within-genre distinction needs an explicitly defined cohort rank.

## Explainability, Accolades and changes

Each explanation includes reference, profile/version, input snapshot, scope, raw memberships, scoring count, distinct publisher count, ranks, weight factors, contribution, exclusion reason, best rank, mean known rank and linked evidence. Mean uses one best exact rank per scoring Curation. Return null when no rank is known.

Core Accolades count first places, top-ten placements and total distinct active memberships. First and Top 10 counts use contributing confirmed exact ranks including ties. Show “Featured in” for all active appearances and “Scored by” for eligible ones. Keep metrics separate. Never attach multiple identical badges from a re-import. Extended awards may show best of year/genre or top percentile. Require a labeled cohort, denominator, date and rank, and suppress misleading tiny cohorts. Proposed minimum for Top 1% is 100 scored Releases with rank ≤ floor(N/100).

Persist profile and input versions. Preview weight, inclusion and algorithm changes with old/new rank, top-ten turnover and affected references. Rebuild into a new generation, publish atomically and retain the prior usable generation for rollback. Distribution by genre, publisher dominance, repeated list overlap and large numbers of long lists are calibration checks. Record parameter changes with actor, rationale and test vectors. Never silently restate historical snapshots.

Use [the worked fixtures](examples/README.md) for regression. The header values and Acclaim numbers in the mockup are visual examples only.
