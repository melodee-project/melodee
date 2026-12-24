# Curations, Acclaim and Accolades

A Curation is an ordered selection of Releases from a public or personal source.
The source text, the durable reference identity and the question of whether this
instance owns the Release are separate facts. Acclaim measures recognition in a
chosen corpus; it does not measure plays, favorites, ratings, ownership or
audio quality.

## Access

Interactive reads require `admin_reports` or `admin_catalog`. Writes require
`admin_catalog`; no additional step-up is required for catalog-curation
mutations (ADR-0102). Automation credentials must hold the matching read or
write scope as well as the account capability. Reports require
`reporting.read` for automation. Network limits are environment-only and are
never editable through the API or UI.

## Importing and reviewing

The administrative API creates a staged import from a URL, pasted text, a
portable JSON document or a bounded CSV, TSV, Markdown, static HTML or XLSX
input. URL imports run `curation_import` jobs and use the dedicated public
document policy; file inputs are parsed in memory. XLSX formula cells are
diagnosed and excluded rather than evaluated. No upload or page body is stored
in PostgreSQL.

```sh
melodee admin curation import --url "https://example.test/ranked.html" --preview
melodee admin curation import --file ranked.csv --preview
melodee admin curation preview IMPORT_ID
melodee admin curation apply IMPORT_ID --revision 1 --yes
```

A preview carries diagnostics, candidate rows and a draft revision. Applying
requires the exact reviewed revision; stale or failed application leaves the
active edition untouched. Identical content records a check without adding
membership or points. Editions are immutable. Activate a historical edition,
archive or restore with the revision-checked commands:

```sh
melodee admin curation edition-list CURATION_ID
melodee admin curation edition-activate CURATION_ID EDITION_ID --revision 3 --yes
melodee admin curation archive CURATION_ID --revision 4 --yes
```

## Matching, references and preferences

References are durable Release identities, not canonical catalog rows. A
reference can be missing without creating an Artist, Release or Track. Clean
unowned references appear as Missing; ambiguous or conflicting identities stay
in review. Merge retains redirects, evidence and a journal; a reviewed split can
restore the recorded allocation. Release merges repoint catalog links
synchronously, while administrative Release deletion unlinks the reference and
preserves its history.

Shared Neutral, Wanted and Ignored preferences attach to reference identity.
Wanted is fulfilled only when every active requirement qualifies; Ignored never
changes true counts or Acclaim. Qualification policies can be read, previewed
and saved at instance, source or Curation scope:

```sh
melodee admin curation policy-get
melodee admin curation policy-preview --data-file policy.json
melodee admin curation policy-set --data-file policy.json --yes
```

## Reports

The consolidated Missing report returns one row per distinct reference, with
`CurationCount` counting distinct active Curation IDs and keeping unknown years
blank rather than inferred. The compact CSV has exactly this header and field
order:

```csv
Artist,Release,Year,CurationCount
```

Use `format=csv` on the API, or:

```sh
melodee admin reports curation-missing --min-curations 2 -o csv --out missing.csv
```

Spreadsheet-safe CSV neutralizes formula-leading text cells. JSON keeps the
lossless source values. Ignored references are excluded by default and their
counts remain available through the report query.

## Acclaim

The scoring profile is versioned and calculated only by the API. For a positive
published rank, the unrounded contribution is
`W × (10 + 90 / √r)`, where `W` is the product of the source and Curation
weights. Unranked confirmed inclusions earn `W × 10`. Arithmetic uses a pure
Rust 256-bit integer square root and persists `BIGINT` micro-points; it never
uses floating-point square roots. Scores are compared and ranked from exact
micro-points, display two decimals, and expose six-decimal explanations. A
reference contributes at most once per Curation; tracking-only memberships are
shown separately from scored evidence.

## Network policy

`MELODEE_CURATION_FETCH_*` controls the dedicated document fetcher. Public HTTPS
is enabled by default with no URL credentials. Every request, redirect and
pagination page is revalidated and resolved to a public address, then pinned
for the connection. Automatic redirects, cookies, service credentials and
caller headers are not used. Defaults bound a request to 5 MiB, a run to 30 MiB
and 20 pages, at most 5 redirects, 20 seconds per request and 180 seconds per
run. The full list is in [Configuration](configuration.md). A source allowlist
may restrict hosts; an explicitly allowlisted loopback host is how controlled
tests use a local server.

Scheduled checks and trusted refresh are opt-in per source. A trusted change
must remain within the configured size, format, ordering and delta limits;
otherwise it returns to review. Failed, blocked or truncated checks never replace
the active edition.


## Acclaim reports and membership cards

The Acclaim report ranks exact stored totals. `scoreScope=selected` recalculates
from the supplied Curation cohort; a cohort on the global report only filters
the already-global rows. The response carries the active generation, exact
micro-point totals, six-decimal and two-decimal display forms, competition rank
and explainable distinctions. `includeBoundaryTies` extends the page when the
last displayed row shares its score with the next row.

```sh
melodee admin reports acclaim --limit 10
melodee admin reports acclaim --score-scope selected --curation-id ID --curation-id ID
melodee admin curation explain REFERENCE_ID
```

Release, Artist and reference pages retrieve one membership card per Curation.
`limit` defaults to 9 and can be raised for an in-place full view;
`includeHistorical=true` includes non-active editions and archived Curations.
The card carries the Curation, source, edition, entry rank/tier, collection
status, preference, contribution and global rank. Tracking-only memberships are
separate from scored contributions; unscored rows never receive a numeric rank.

## Extended analysis, saved views and planning

The Curation report family covers overview counts, completion by Curation,
most-frequently-curated appearances, missing Artist identities, by-Artist
Acclaim, decade/genre distributions, pairwise overlap with Jaccard similarity,
source analysis, and daily progress with recent fulfillment events. The
acquisition planner simulates a distinct-reference budget by strategy and labels
results as recommendations, not an optimum. It changes no holdings or media.

```sh
melodee admin reports curation-overview
melodee admin reports curation-completion
melodee admin reports curation-overlap
melodee admin reports curation-plan --budget 10 --strategy most-completions
melodee admin curation view-list
```

Saved views are account-scoped predicates, columns and sort definitions. They
store no credentials. `GET/POST /api/v1/admin/reports/curations/views` and
`DELETE .../views/{id}` require the read policy for listing and
`admin_catalog`/`catalog.admin.write` for mutation.

## Repair

`POST /api/v1/admin/curations/reconcile` and `.../recalculate` support a
side-effect-free preview and a coalesced, cancellable Curation reconciliation
job. Interactive callers need `admin_catalog` or `admin_jobs`; automation callers
need the matching catalog-write or operations-write scope. A preview reports
pending work and active Curation count without enqueueing.

```sh
melodee admin curation reconcile --preview
melodee admin curation recalculate --yes
```


## Admin UI

The Admin UI exposes the same operations under **Library → Curations**. The
index supports search/state filters, table/grid views, import, sources and the
Missing & Wanted review. A Curation detail shows the exact release rank/tier,
collection state, effective preference, contribution and global Acclaim, with
pre-tab counts (`All releases`, `In library`, `Missing`, `Wanted`), Wanted and
Ignored controls, metadata/weight editing, edition history, archive/restore and
portable export. The Release and Artist detail pages add a **Curation lists**
tab with the 9-card summary and in-place full expansion.

**Reports → Acclaim** separates *Overall Acclaim*, *Filter global results* and
*Score using selected Curations*. The explanation drawer shows exact
micro-points and every contributing Curation. **Reports → Curation reports**
carries overview, completion, overlap, by-Artist, missing-Artist, decade/genre,
source, progress and acquisition-planner views plus per-account saved views.
**Library → Curations → Sources** also edits the instance qualification policy
and previews its classification impact before saving.

Actual completion is available targets divided by all targets. Adjusted completion
includes partial targets and excludes references explicitly marked Ignored; a
zero eligible denominator is reported as unavailable rather than 0%.
