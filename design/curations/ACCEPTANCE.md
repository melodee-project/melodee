# Acceptance and traceability

Use a disposable installation with the [fixture instructions](examples/README.md). Start each scenario from its stated baseline. Assert results via the API and the relevant Admin UI or CLI, including database-backed integration evidence where state changes. Every scenario below describes a pass condition. None claims a passing implementation.

## Required end-to-end demonstrations

**From a URL to a collection gap.** Submit a public ranked source through the Admin UI using a deterministic test transport. Review the draft, approve it and open the new Curation. No hand-edited intermediary file is needed. On the Sales example, apply Top 10 and Missing, see ranks 2, 4, 7 and 10, then export four rows. Selecting Wanted yields only Paper Satellites. Filter by Release year and check that 1979 does not become 1980 just because the chart is from 1980.

**From a consolidated gap to fulfillment.** Import the four fixture Curations and confirm their mapping decisions. Compare the filtered and full consolidated result to the supplied CSV. Put qualifying synthetic media for Paper Satellites into a watched inbound directory. Observe automatic ingestion and automatic fulfillment without manually invoking either. Its three memberships update, Readers completes, its cards are reachable on Release detail and its Acclaim remains 209.240744.

**From recognition to evidence.** Inspect the White Album in the global Top 10, open its 300.00 breakdown, see three firsts, one tracking-only card and four distinct active Curations. Open a card and land on the correct highlighted entry. Follow Back to the same card with focus restored. Demonstrate the scope change to 200.00 for Editors and Readers.

## Core scenarios

| Test | Requirements | Setup and action | Pass condition |
|---|---|---|---|
| T01 | CUR-01, CUR-02 | Process [ranked markup](examples/ranked.html) and [chronology](examples/chronological.html) via simulated public URL and file | Three entries with ranks 1, 2, 2. Two chronological positions 323, 324, one named tier, zero numeric ranks. Ignore sidebar noise. |
| T02 | CUR-01, CUR-11 | Paste text, create manually, upload quoted CSV, TSV and JSON. Try [review.csv](examples/review.csv). | Preserve Unicode and internal punctuation. Surface missing Artist, repeated position and invalid rank. No silent row drops or automatic apply. |
| T03 | CUR-02, CUR-12 | Refresh unchanged content, then edit a rank, remove one item and add another. Publish, archive, restore. | No score growth on retry. Show exact diff, one active edition, accurate historic ranks and reversible totals. Archived memberships leave current views. |
| T04 | CUR-03, CUR-05 | Apply Top 10 and Missing, sort by score, search and toggle grid. Clear and return. | Original ranks survive. Tabs reflect filters, full completion remains scoped to the edition, and state persists across navigation. |
| T05 | CUR-04 | Test alternate names, equal titles, regional editions, unknown years, conflicting group IDs, a live version and a band member. | Only corroborated identities auto-link. Discovery-only alias and relationship matches require confirmation. No new canonical rows, changed credits or listener changes. |
| T06 | CUR-04, CUR-08 | Reject wrong candidate. Merge two references, reassign an entry, refresh and replay. | Rejection survives. Redirects are acyclic, impacted preferences reviewed, marks and scores deduplicated. Historical evidence remains available. |
| T07 | CUR-05, CUR-10 | Combine all four fixtures, filter minimum two appearances, compare UI/API/CLI and forced two-row pages. | Four unique rows, counts 3/2/2/1, three rows after minimum two. Full CSV matches [expected output](examples/expected-missing.csv) in header, values and order. No extra page data or truncation. |
| T08 | CUR-05, CUR-09 | One reference satisfies two of three different edition requirements. Add a duplicate unmet source row. | Exactly one missing row with count 1 and total appearance count 3. Expose which edition is required. |
| T09 | CUR-06 | Evaluate [expected scores](examples/expected-acclaim.csv), exclusions, zero weight, tied ranks, shuffled rows, repeated re-import and pagination. | Exact six-place totals and deterministic order. No duplicate points. Unscored membership never gets a fabricated numeric rank. |
| T10 | CUR-06, CUR-10 | Select two lists, then filter global results. Create tied scores at the tenth position. | Recalculation versus result filtering produces 200 versus 300. Top ten honors stable ordering, optional boundary ties and clear rank labels. |
| T11 | CUR-07 | Simulate 0, 1, 9, 10 and 37 memberships. Include unranked, tiered, tied, tracking-only and historical memberships. | Accurate active count, first nine and expandable remainder, one card per Curation, correct rank and source link, historical access and no duplicate awards. |
| T12 | CUR-08, CUR-09 | Execute the watched-ingest scenario, deliver duplicate and out-of-order events, then remove availability. | Three requirements fulfilled, one Wanted fulfillment, one new completion. Correct availability reversal with unchanged scores. No duplicate events or fabricated playback state. |
| T13 | CUR-08, CUR-11 | Stop a worker, skip an event, restart, schedule repair, merge and delete the canonical Release. | Durable work converges. Merge follows survivor. Deletion preserves source evidence, unresolved or missing status and no stale ownership. |
| T14 | CUR-09 | Test 87/100 with ten ignored gaps, zero eligible items, one known shortfall, an unreadable linked Release and uncertain match. | Actual 87%, adjusted 96.7%, zero denominator clearly labeled. Distinct status controls, retained history and accurate exports. |
| T15 | CUR-03, CUR-10 | Check desktop, tablet, mobile and 200% zoom in light and dark. Use keyboard only. Test long titles, broken artwork, denied actions and stale state. | Approved hierarchy, readable contrast, labeled counts, safe focus, no clipped controls and actionable recovery. Capture visual comparisons. |
| T16 | CUR-10, CUR-11 | Change editions while paging or exporting. Retry with different credentials or expired snapshot. | Stable results or explicit refresh. No hidden rows, stale mixing, unauthorized facets, counts or cached downloads. |
| T17 | CUR-11 | Exercise anonymous, listener, read-only, scoped automation and authorized admin operations including direct URLs and write requests without proper browser protections. | Apply the documented permission matrix, no protected content before authorization, denied actions have no side effects. |
| T18 | CUR-01, CUR-11 | Mock unsafe destinations, mixed DNS, redirect changes, loops, oversized responses, scripts, unsafe spreadsheet cells, timeouts and access barriers. | Fetches constrained on every hop. No code execution, credential leakage, unsafe exports or activation. Prior edition intact. Use test doubles only. |
| T19 | CUR-11, CUR-12 | Apply stale previews, parallel edits, cancel during build, simulate retry after lost reply. | Conflicts require renewed review. Readers see coherent generations. Prior version survives failure, replay produces one activation. |
| T20 | CUR-08, CUR-11 | Upgrade, restore and rebuild in both PostgreSQL modes. Run the [scale workload](OPERATIONS.md) alongside ingestion. | Reproducible data, no changed media, no unbounded work. Capture actual latencies, query plans and coverage against targets. |
| T21 | CUR-02, CUR-04, CUR-06 | Review one combined entry naming two albums (flagged in Core review), two source positions for the same album, missing year and tier badges. | Preserve source rows, flag combined row without silent multi-album invention, collapse duplicate album to one contribution, preserve unknown year and null rank. |
| T22 | CUR-06, CUR-10 | Compare global top ten containing gaps with highest ten missing when several leaders are owned. | The two queries return the proper distinct cohorts and preserve global rank. Each displayed total links to its exact input set. |

## Extended and future verification

| Test | Requirements | Pass condition |
|---|---|---|
| T23 | CUR-13 | Multi-page HTML pagination detects loops/gaps and requires review on count mismatch. Scheduled checks obey rate limits and trust rules. A page loss or changed ranking semantics forces review. A successful qualifying change notifies once and links to a diff. |
| T24 | CUR-14 | Overlap shows correct intersection and union. A two-album plan closing one list counts it once. Saved filters, daily snapshots and fulfillment causes remain reproducible. |
| T25 | CUR-15 | Split a combined multi-album entry into separate targets preserving parent rank, and split a mistaken reference merge. Round-trip a portable Curation (including mixed ranked/null bonus rows and optional multi-target entries) and compare normalized metadata and ranks. Spreadsheet and Markdown imports preserve data safely. Policy previews show old and new outcomes. |
| T26 | CUR-16 | Before enabling any future surface, document authorization, compatibility and tests. Core imports still work with all optional integrations absent. |

## Evidence required at implementation time

Record the requirement and test IDs, test path, fixture, revision, environment, command, observed result, expected result and artifact or measurable assertion. Include tests for numerical properties, parser failures, database transactions, actual watcher integration, authenticated browser journeys, CLI snapshots, accessibility and scale. Keep synthetic fixtures offline. Mark live-publisher verification separately. Distinguish failed, blocked, skipped and passed with reasons. Do not substitute screenshots or unit tests for end-to-end proof.
