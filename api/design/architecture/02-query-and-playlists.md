# Search, MQL, preferences, and playlists

**Baseline:** 0.2.0 · 2026-11-29  
**Authority:** Canonical search, MQL-based Dynamic Playlists, portable listener state, and CLI playlist workflows are accepted product decisions. Field spellings, grammar details, pagination mechanisms, and request shapes below are proposed contracts unless identified as historical examples.

Search and playback selection operate on canonical Tracks. Release membership supplies context without multiplying the underlying identity. A listener can discover a Track through its main Artist, a featured Artist, a Real Release, or a Virtual Release and still encounter the same favorite, rating, and listening history.

Related documents: [catalog architecture](01-catalog.md), [API and clients](07-api-and-clients.md), [migration](08-migration.md), [decisions](../DECISIONS.md), [acceptance criteria](../ACCEPTANCE.md), and [validation register](../VALIDATION.md).


Quality and reporting integration (0.2.0): MQL supports typed quality, assessment status, concern and technical asset fields subject to its authorized registry; unknown/stale values have explicit null/status semantics, not zero. Reads do not trigger per-Track reassessment or external lookups. Reporting supplies canonical query dimensions and bounded exports; MQL stays read-only, not arbitrary aggregation SQL. See [MQS](09-mqs.md) and [Statistics and reporting](10-statistics-and-reporting.md).

## 1. Search experience and result semantics

### 1.1 Three first-class searchable entities

The native API and administration UI must search Artists, Releases, and Tracks. A unified search can return separate typed result sections; dedicated entity searches remain available for precise administration and CLI use. A Track search must not be implemented as an indirect search of Release titles.

The ordinary listener path must support a query such as `Friends In Low Places Garth Brooks`, returning the matching canonical Track with enough Artist and Release context to identify it. A Track is not hidden simply because the user does not know which Release contains it.

Artist participation is an explicit part of matching. Searching for Dua Lipa returns eligible Tracks credited to her as a primary, joint, or featured performance Artist. Each canonical Track appears once in the Track result set even if several credits or Release memberships match. The response can list relevant containing Releases without creating repeated Track rows.

A featured credit does not make that Artist the main Artist of the containing Release. Artist pages may provide distinct collections such as main Releases and Track appearances. The distinction follows structured relationships and must not be inferred from a concatenated display name.

### 1.2 Relevance and ambiguity

Relevance should use the chosen display name, accepted aliases, normalized search terms, structured credits, and entity context. A provider's source text is not automatically a trusted alias. Exact and strong contextual matches should rank above broad fuzzy matches, while ambiguity remains visible where names collide.

The initial search implementation should use PostgreSQL facilities and measured indexes before introducing another mandatory service. Candidate selection and relevance must be evaluated on punctuation, diacritics, non-Latin text, very short names, multiword titles, and same-name Artists. Choosing a search engine or language tokenizer without those fixtures is not an acceptance result.

The API must expose stable entity IDs, matching context where useful, pagination, and an explicit distinction between available and unavailable media. A matching unavailable Track can remain discoverable according to product policy; a client must not mistake it for a successful playable result.

Administrative search additionally needs filters for unresolved work, merge redirects, source identifiers, missing assets, provider conflicts, editorial locks, and affected jobs. These controls belong to administrative authorization scopes. Ordinary listener queries must not reveal private ingestion paths, provider credentials, account information, or internal evidence payloads.

## 2. Unicode, punctuation, and serialization

A title such as `This is "SPECIAL"` is valid catalog text. Fixing an API serialization defect by removing the quotes corrupts metadata and does not satisfy the requirement.

Display text and search keys have separate responsibilities. Preserve meaningful Unicode and punctuation in the selected display value. Produce normalized search keys using one documented strategy with fixtures for the supported scripts. An alias or normalized key must never replace the authoritative identity or silently alter a legitimate Artist name.

At each boundary:

- Use a typed JSON serializer for API payloads; do not concatenate JSON strings manually.
- Use the appropriate XML serializer in compatibility adapters and encode attribute/text contexts correctly.
- Use URL-building libraries for query and path components.
- Use parameterized database queries for values and allowlisted server-owned mappings for field and sort identifiers.
- Render titles as text in React; source metadata must not become executable HTML.
- Address media by stable identifiers and versioned references, not by interpolating untrusted titles into filesystem paths.

The following is a **serialization example**, not a finalized API request schema:

```json
{"title":"This is \"SPECIAL\""}
```

Verification must include quotes, backslashes, ampersands, angle brackets, apostrophes, combining marks, emoji, non-Latin scripts, and legitimate punctuation in Artist names. Tests must round-trip through the actual serializer and consuming clients. Passing a string-only unit test does not prove that a native client or compatibility adapter handles the title correctly.

## 3. MQL as the shared query language

Every Dynamic Playlist is a saved MQL definition. The API, CLI, and administration tools use one server-owned parser and evaluator. Clients may provide editing assistance, but they do not maintain independent semantic implementations.

MQL describes permitted catalog queries. It is not raw SQL, a general scripting engine, or a way to bypass authorization. Parsing, type checking, permission checks, planning, and execution must be distinct stages with actionable errors.

```mermaid
flowchart TD
    INPUT[MQL text] --> PARSE[Parse and type check]
    PARSE --> AUTH[Apply user scope]
    AUTH --> PLAN[Build bounded query plan]
    PLAN --> EXEC[Execute parameterized query]
    EXEC --> RESULT[Canonical Track results]
    PARSE --> ERR[Structured validation error]
    AUTH --> ERR
    PLAN --> ERR
```

### 3.1 Typed field registry

A versioned registry defines each public field's type, permitted operators, scope, null behavior, cost classification, and supported sort operations. The public registry contains no SQL identifiers or implementation expressions.

| Field family | Required semantic capability | Important constraint |
| --- | --- | --- |
| Track metadata | Title, duration, explicit variant attributes, availability | Missing values have defined behavior; a live label alone is not the entire identity policy. |
| Artist participation | Canonical Artist ID, accepted names, credit role | Multiple matching credits produce one Track result. |
| Release context | Membership, main Release Artist, date, classification, Real or Virtual type | A Track with several matching Releases still counts once. |
| Genre | Membership in the fixed vocabulary | No arbitrary vocabulary growth from imported tags. |
| Current user's state | Favorite, rating, dislike, last played, accepted play totals | The authenticated evaluation context supplies the user. |
| Authorized aggregates | Explicit shared statistics such as eligible ratings | Private user-state visibility cannot be inferred from a query shortcut. |
| Administrative state | Ingestion/reconciliation attributes where supported | Administrative scopes required; fields absent or denied for ordinary clients. |

Exact field names, operator spellings, precedence, null semantics, and schema versioning are implementation gates. The supplied historical examples `starred:true`, `rating:>0`, and `anyRating:>0` establish useful behavior, not a final grammar. Legacy entity and limit names in those files must not propagate obsolete terminology into the new native contract.

The new language must handle quoted literals and escaped delimiters unambiguously. Errors should identify a character range, stable error code, and useful correction. Unknown fields must produce a validation error rather than a silent empty playlist. The API should expose a validation endpoint and a bounded preview suitable for the administration UI's MQL editor and the CLI.

### 3.2 Security and cost controls

The evaluator injects authorization and current-user scope independently of the text. A user cannot select another person's favorites merely by naming their account. A public Dynamic Playlist containing a current-user predicate evaluates against the requesting user's eligible state; public visibility of the definition does not publish its creator's private preferences.

A field analogous to historical `anyRating` requires an explicit eligible population and privacy rule. It must not become a side channel for querying another listener's hidden activity. Shared aggregate fields and private personal fields need distinct permissions and documented semantics.

Execution limits must cover input length, nesting, expression count, permitted joins, expensive text operations, maximum results, runtime, and cancellation. Values remain query parameters. Field names and sort expressions resolve through server-owned allowlists. An authenticated administrator may receive larger limits where justified, but an unlimited query must not starve streaming or ingestion control requests.

The initial implementation should reject unsupported features clearly. A small reliable language is preferable to undocumented parsing shortcuts that later become compatibility obligations. Persist the language version with a saved definition and provide explicit validation/migration when a version changes.

### 3.3 Deduplication, ordering, and random results

Canonical Track deduplication occurs before limits and automatic random selection. A Track present on five Releases must not receive five times the selection probability or consume five result slots.

Stable ordering requires a deterministic tie-breaker based on canonical identity. Random pagination must use a declared evaluation session or equivalent stable seed and catalog-generation strategy. Reissuing a fresh random sort on every page can repeat or omit items and is unacceptable for queue construction.

The physical strategy remains to be selected: for example, a bounded materialized result set for a session, or a deterministic seeded order with a well-defined membership snapshot. The selected design must bound memory/storage, expire sessions, document behavior when Tracks are added or removed, and handle preferences changing during a session. It must not create an unbounded per-user copy of the full catalog in PostgreSQL.

A Dynamic Playlist evaluation can change between sessions as the catalog and user state change. An explicit exported snapshot is a static ordered result at a stated time. Those are different artifacts and must be labeled accordingly.

## 4. Preferences and genre exclusions

### 4.1 Canonical listener state

Favorites, ratings, and dislikes are attached to the authenticated user and canonical Track ID. The API must accept redirected historic IDs where appropriate and return the resolved canonical ID. A response viewed through a Real Release and a response viewed through a Virtual Release must show the same current preference.

Preference writes need idempotent semantics and concurrency control. `set favorite=true` is safe to retry; an unqualified `toggle` is not a suitable network mutation contract. Clients should reconcile optimistic updates against the returned authoritative state and revision.

A favorite and a numeric rating are distinct facts. Do not silently synthesize one from the other unless a declared migration policy explicitly requests it. Likewise, a disliked Track and an excluded genre operate at different scopes. The API and UI should make both effects understandable.

### 4.2 Small fixed genre vocabulary

Genre is a deliberately modest feature. Use a version-controlled ID3/Winamp-derived vocabulary with explicit import/export mappings and a Melodee **Christmas** extension where required. The exact upstream list/version and numeric mappings must be verified before freezing that registry. The design does not claim that Christmas is a member of every historical upstream list.

A Track can have several genres. An imported spelling can map through a controlled alias table; unknown values can map to `Other` under the selected policy, while absence remains distinguishable from an explicit unknown classification. Ingestion must not create a new canonical genre for every provider string. Keep useful original tag text as bounded source metadata where needed for later correction.

Genre mapping must not collapse substantively different labels merely because they share a word. Editor changes and bulk corrections take precedence over provider refreshes. No AI genre-classification project is required for the initial product.

A user can exclude Christmas from automatic/random playback. That exclusion applies to automatic selection, recommendations, and eligible Artist shuffle behavior. It does not hide Tracks from search, remove catalog memberships, or block a user's explicit play request. A selected static playlist retains its authored content unless the listener explicitly chooses a filtering mode.

The distinction between a user-authored MQL predicate and playback-level default exclusions must be visible. A preview should explain which policy will apply when the playlist is played. A manual request for Christmas material must not silently yield an empty result because an unrelated automatic-play preference was applied without explanation.

The system can exclude correctly classified Tracks. It cannot guarantee that every untagged seasonal Track will be recognized. Bulk correction and searchable genre inspection address that data-quality problem without adding a complex taxonomy service.

## 5. Static and Dynamic Playlists

### 5.1 Static Playlist structure

A static Playlist has a stable identity, owner, visibility, name, optional description/artwork, revision, and ordered entries. Each entry has its own stable ID and references a canonical Track. The same Track can appear more than once intentionally.

Entry identity matters for editing, synchronization, and concert sets. If a Track appears in an opening section and again in an encore, moving or deleting one occurrence must not modify the other. Updates use a Playlist revision or equivalent conflict control; concurrent reorder operations must not silently overwrite one another.

Optional sections can represent opening act, main act, intermission, and encore without creating artificial Tracks. Concert metadata such as event name, venue, and date can describe the Playlist. These fields must remain optional so that ordinary simple lists remain easy to create and edit.

Missing or temporarily unavailable media does not silently delete a Playlist entry. The client shows its state and permits correction. A canonical merge redirects the entry while preserving order and occurrence identity.

### 5.2 Dynamic Playlist structure

A Dynamic Playlist stores a versioned MQL definition, result policy such as ordering and limit, visibility, owner, and revision. The authoritative content is the query, not a permanently copied membership list. Evaluated results can be cached within a bounded policy using catalog generation, query version, evaluation user, and relevant preference revisions.

Personalized evaluations must never share a cache entry across users merely because the query text is identical. Shared visibility grants access to the definition and its permitted evaluation behavior; it does not grant access to the owner's private data.

The UI and CLI must distinguish editing the definition from exporting its current results. Converting a snapshot to a static Playlist is an explicit action. Reimporting a dynamic definition must not silently replace it with whichever Tracks happened to match during export.

## 6. Concert playlist import

The CLI must make a terminal-oriented concert workflow practical. An operator can provide an ordered set list containing performing Artist, Track title, optional section, and optional contextual information about a cover. An import preview resolves each position and shows the selected canonical Track, alternatives, or reason for no match.

The default resolution intent is the performing Artist's studio Track when the operator has supplied that Artist and has not requested a live version. A cover performed at the concert does not justify substituting the original Artist's Track silently. If the performing Artist has no matching studio Track in the catalog, the import should report that absence and allow an explicit alternative decision.

Example behavior:

| Set-list input | Expected resolution |
| --- | --- |
| Main act, title with one unambiguous studio match | Select that canonical Track. |
| Main act, title with studio and LIVE variants | Prefer the studio Track under the stated default; show the variant distinction. |
| Main act performs a cover; only original Artist's version exists | Unresolved with an optional suggested alternative; no silent substitution. |
| Same Track appears twice in the supplied set list | Preserve two ordered entry occurrences. |
| Ambiguous same-name Artists | Require stronger identity evidence or an explicit selection. |
| Track temporarily unavailable | Preserve the resolved identity with an availability warning if the selected import mode allows it. |

A review result should be machine-readable so the operator can edit a mapping file or supply canonical IDs and rerun without redoing completed work. The importer must not search the internet or invent missing content as an implicit consequence of a playlist import.

## 7. Import, export, and CLI contracts

Playlist portability is an API capability exposed through the CLI, not direct database access. The native lossless interchange format must preserve Playlist and entry semantics, sections where present, ordering, deliberate repeats, and dynamic definitions. JSON is the expected baseline; exact schema and version are to be finalized. CSV, text set lists, and M3U8 can provide useful adapters with documented information loss.

An exported reference should carry source-instance identity and stable canonical IDs where available, plus enough descriptive metadata and typed external identifiers for reconciliation on another instance. An ID from one Melodee instance is not assumed to identify an entity on every other instance. A human-readable title alone is not a reliable portable key.

Supported import operations must distinguish **create**, **append**, and **replace**. A dry run reports matches, ambiguities, unavailable Tracks, omissions, conflicts, and the resulting order before mutation. Replace is explicit and revision-guarded; an unresolved import must not erase an existing usable Playlist as a side effect of a partial match.

Idempotency applies to the import operation, not to Track uniqueness within the Playlist. Replaying the same import request must not append its contents twice. An input intentionally containing the same Track in two positions must still create both entries once.

Favorite-list import uses the same reconciliation service but writes canonical user preferences. It supports preview, current-user authorization, explicit administrator targeting where authorized, idempotent apply, and unresolved records retained for later resolution. A failed match must remain an actionable import item rather than being discarded. Detailed legacy state rules are specified in [migration](08-migration.md).

CLI output must support concise tables for interactive review and structured JSON for scripts. Errors need stable machine codes and nonzero exit status where appropriate. Long-running imports expose a durable run ID, progress, and a retrievable result rather than requiring one fragile terminal session to remain connected.

## 8. Required acceptance scenarios

- Searching an Artist returns their primary, joint, and featured performance Tracks once each, while preserving correct Release main attribution.
- A literal title containing embedded quotes survives API serialization, search, administration editing, Android display, desktop display, and supported protocol adapters.
- One current-user favorite query produces different authorized results for two users without cache leakage.
- Unknown or unauthorized MQL fields fail explicitly; adversarial query values cannot become SQL expressions.
- Joining through several matching Release memberships does not duplicate Track results or change automatic random-selection weighting.
- Random result pagination remains stable within its documented session semantics and releases resources on expiry.
- Christmas exclusion prevents appropriately tagged Tracks from automatic playback while explicit search and play remain available.
- Concert import preserves order, section context, and deliberate repeat occurrences; it reports a missing cover performance without substituting another Artist silently.
- Replaying a playlist or favorite import applies the intended effects once, while a failed partial import remains recoverable.
- Dynamic-definition export/import preserves the query, and snapshot export/import preserves the evaluated static order.

These scenarios define the product contract. Fast parser and transformation tests belong in the ordinary development cycle; database, client, protocol, and scale verification belong in their respective targeted suites.
