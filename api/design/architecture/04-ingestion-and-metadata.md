# Ingestion, duplicate prevention, and metadata

**Baseline:** 0.2.0 · 2026-11-29 · America/Chicago  
**Status:** Accepted behavior and priorities; workflow structures and adapter interfaces are proposed engineering contracts. Exact matching thresholds, provider versions, and AI models remain validation items.


Quality and reporting integration (0.2.0): Apply [MQS](09-mqs.md) required-field/valid-audio checks and deterministic component assessment within inspection/resolution and before publication. Use the first-class Melodee Catalog Provider for validated applicable facts. Separate metadata authority and audio preference from CMA equivalence. For every logical input generation, capture milestones, committed dispositions/effects and stage times as specified in [Statistics and reporting](10-statistics-and-reporting.md). A retry is an attempt, not a new committed outcome. Missing facts go to bounded resolution/review; no invented year or fabricated Artist.

## 1. Purpose and priority

Inbound processing turns acquired files into canonical, searchable, playable Tracks while preventing duplicate Artists, Releases, Tracks, and unnecessary audio copies. It must preserve genuinely new content, explain every consequential decision, and recover safely after retries, crashes, and provider outages.

The priorities are:

1. Prevent duplicate identity and protect unique accepted content.
2. Reach playable publication promptly using bounded local work.
3. Make decisions, failures, and required editor actions understandable.
4. Improve metadata and artwork without placing optional external services on the normal playback path.

A new collection may contain no new audio but still add a useful Virtual Release and its ordered memberships. An ordinary reissue may improve preferred audio or add studio delta Tracks to an existing canonical Release. Ingestion must evaluate those independent effects before deciding that an input is useless.

## 2. Inbound locations and file readiness

Administrators can register multiple inbound locations. The system records the location and observed relative source path without treating either as canonical identity. Watchers can reduce discovery latency where reliable; periodic reconciliation supplies completeness for missed events, restarts, and network-mounted storage.

Discovery does not mean readiness. An input can still be copying. The implementation should support an explicit completed-drop convention where available and otherwise use bounded stability checks, successful probing, and source revalidation. A constant size for one sample is not proof that a writer has finished.

Each discovered item gains a durable operation identity, observations sufficient to detect changed content, and a source-custody state. If a source changes while being processed, the old plan becomes invalid. Do not delete or rename a new replacement merely because an earlier operation owned the same pathname.

Working staging is an internal recovery mechanism. The user need not manually promote every Release through multiple scheduled folders. Review staging is reserved for ambiguity, corruption, unsupported content, and explicit editorial decisions.

## 3. Continuous workflow

```mermaid
flowchart TD
    A[Discover and acquire] --> B[Inspect and resolve]
    B --> C{Decision}
    C -->|Accepted changes| D[Prepare required assets]
    C -->|Uncertain| E[Review with evidence]
    C -->|No accepted change| F[Confirm retained content]
    E --> B
    D --> G[Publish catalog changes]
    F --> H[Apply source policy]
    G --> H
    G --> I[Enrich asynchronously]
```

Inspection includes local tags, media properties, hashes, and progressively acquired matching evidence. Artist, Track, and Release resolution produce a plan. Only accepted new assets or upgrades incur canonical audio conversion. Publication installs all required relationships under explicit identity and revision checks.

The normal successful path is event-driven. It does not wait for separate hourly promotion and indexing schedules. Required search visibility is part of publication completion; optional biographies, additional images, or distant provider lookups can follow later.

Pipeline stages may be separate durable job types, but they share operation identity, source custody, and progress. An administrator sees one coherent inbound result rather than unrelated jobs with no explanation of their dependencies.

## 4. Evidence hierarchy and candidate generation

Matching is a staged evidence decision, not a normalized-title join:

| Evidence | Useful conclusion | Limitation |
| --- | --- | --- |
| Verified byte digest and size | Exact byte reuse is possible | Does not independently prove Artist or Track identity |
| Trusted external identifiers with entity type | Strong candidate relationships | Providers can be wrong; an identifier for a Release is not a Track identifier |
| Scoped, confirmed alias and manual decision | Reuse an established interpretation | Context and negative decisions must remain applicable |
| Audio fingerprint and duration | Candidate Track equivalence across some byte differences | Similarity is fallible; edits, live variants, and remixes need context |
| Title, credits, Release context, sequence, date | Narrow candidates and explain conflicts | Text equality is insufficient to authorize a merge |
| Model recommendation | Prioritize an ambiguous candidate and explain evidence | Model confidence is not proof of audio equivalence |

Build indexed, bounded candidate sets before expensive comparisons. A library of hundreds of thousands of Tracks must not trigger every-input-against-every-Track comparisons. Candidate generation must still allow alternate names and known remaster relationships; over-narrow filters must be tested against the intended CMA cases.

Opaque fingerprint payloads belong in file storage. PostgreSQL holds small typed summaries, algorithm/version references, candidate indexes where justified, and decision metadata. The binary-object prohibition applies to fingerprints and provider caches as much as audio and images.

Do not adopt an arbitrary similarity percentage as an accepted truth rule. Thresholds must be evaluated against representative positive and negative examples, including remasters, short interludes, live Tracks, edits, covers, classical performances, and deliberately similar titles.

## 5. Artist resolution before creation

Parse credit syntax into candidate roles while retaining the original billing text. A string such as `Elton John ft. Dua Lipa` proposes an Elton John primary credit and a Dua Lipa featured credit. It does not become an Artist. Punctuation in established names is not a universal splitting rule.

For each inbound batch, normalize candidate lookup forms once, resolve repeated credits together, and reuse provisional resolutions throughout the batch. A compilation with 23 Tracks credited to the same new Artist must not create 23 Artists. Track-level participation does not imply Release ownership.

The create boundary must also coordinate across workers. A lookup followed by an unguarded insert is insufficient. The proposed implementation uses a narrow resolution lock or equivalent transactional coordination around a scoped identity candidate, followed by a fresh lookup immediately before creation. The database enforces trustworthy identity bindings and other valid uniqueness constraints. It does **not** make normalized Artist name globally unique because different real Artists can share a name.

When ambiguous existing Artists are found, adding another indistinguishable Artist is not an acceptable default escape. Preserve an unresolved credit or route the bounded case for review while allowing unrelated items to progress. A confirmed new same-name Artist needs disambiguating evidence and a decision that subsequent imports can reuse.

`Various Artists` is the reserved main Release Artist for confirmed multi-Artist Releases. It is not a placeholder for unknown or unresolved metadata. Theater, Original Cast, Soundtrack, and Classical remain classifications or credit context, not fabricated system Artists.

## 6. Separate media action from catalog action

A single mutually exclusive label cannot describe every useful import. The proposed plan carries two related decisions:

| Media action | Meaning |
| --- | --- |
| Reuse | An acceptable asset already exists; no new canonical audio is needed |
| Add | Preserve a newly accepted Track's audio |
| Upgrade | Replace the preferred selection for an existing Track after policy checks |
| Hold | Retain source custody pending review or recoverable failure |
| Reject | Input cannot be accepted under the explicit policy; retain or quarantine according to disposition rules |

Catalog actions can independently create a canonical entity, add a Release Membership, add a structured credit or external link, append accepted delta Tracks, update unlocked metadata, or make no change. Every action specifies the existing identities and revisions it expects.

For example, a greatest-hits collection containing 15 known Tracks and three new Tracks can produce 15 reuse actions, three add actions, and 18 ordered memberships in one Virtual Release. The 15 reused Tracks retain their favorite state and audio references. Subsequent import of the same collection adds nothing twice.

A deluxe input matching an original Release can reuse most Tracks, accept an improved remaster for selected Tracks, and append unique studio material. A live bonus Track is not silently reclassified as the studio Track. Explicit exclusion or separate acceptance of such material follows catalog policy and editorial intent.

## 7. Preferred audio decisions

The authoritative quality contract is [MQS](09-mqs.md): quality comparison distinguishes known provenance, integrity, encoding history, meaningful audible differences, and administrator preference. Mandatory validation and CMA equivalence are gates; scores do not merge identities. Metadata, audio and membership changes are independent. A larger file, later release date, higher declared bitrate, or higher sample rate is not automatically a better asset.

Manual locks take precedence. An upgrade must remain the same accepted Track identity; a materially different remix or live Track is a separate Track. When equivalence or preference is uncertain, retain the current preferred asset and hold the candidate for review.

The storage publication protocol in [Storage and media](03-storage-and-media.md) creates immutable output, verifies it, updates the preferred reference, and safely retires unused bytes. Favorites, playlists, and listening state remain attached to the Track throughout.

## 8. Idempotency and concurrency

Execution can occur more than once. **Observable effects must be idempotent.** A retry must not create a second Artist, Track, Release, membership, preferred asset revision, or user notification for the same intended outcome.

Use distinct identities for the inbound operation, its attempts, content observations, and approved plan. A plan's idempotency boundary covers both media and membership actions. Stable entry identity is necessary where a Release intentionally repeats a Track; uniqueness on only `(release_id, track_id)` would erase valid occurrences.

Worker leases include a changing ownership token. Publication rechecks that token and the relevant catalog revisions. A stale worker cannot commit after another worker has reclaimed the job. Files already written by stale work remain owned temporary or orphan candidates until reconciliation; they are not silently attached.

Resolve the “two inputs both believe the Track is new” case at the final catalog mutation boundary, not merely in an in-memory cache. Integration tests must overlap actual database transactions, not just call two resolver functions sequentially.

## 9. Source custody and cleanup

The system distinguishes an ordinary inbound drop from ingestion of the existing collection. Their cleanup authority differs:

| Source mode | Default behavior |
| --- | --- |
| New inbound drop governed by configured processing policy | Cleanup only after accepted publication or verified reuse and all useful catalog effects are durable |
| Existing C# collection during migration | Read-only acquisition; no rename, overwrite, or deletion without separately authorized cleanup |
| Ambiguous, unsupported, or corrupt input | Preserve source or owned quarantine with reason and review controls |
| Source that changed since acquisition | Invalidate old cleanup authorization and reconcile the new observation |

“Duplicate” does not itself prove that deletion is safe. The surviving asset must be verified and available under a valid catalog reference. A provider identifier match alone is not proof that the only local audio copy can be discarded.

Source cleanup runs after publication with its own retryable checkpoint. Cleanup failure does not make a successfully published Track unplayable. Logs explain that the catalog effect succeeded and source cleanup remains pending.

## 10. Provider architecture

`melodee-metadata` supplies bounded adapters with explicit capabilities. An adapter returns evidence and candidate field values; it does not directly rewrite canonical identity, override manual locks, or import an external provider's entire domain model.

The first provider strategy is:

| Source | Intended use | Required boundary |
| --- | --- | --- |
| Embedded local metadata and selected files | Initial titles, credits, sequence, dates, artwork, media properties | Untrusted input; preserve source values separately from accepted canonical values |
| Operator-provided MusicBrainz snapshot in decentdb | Local identity and relationship lookup | Snapshot version, conversion schema, and adapter compatibility explicitly recorded |
| MusicBrainz remote API | Optional lookup fallback or refresh | Shared rate budget, proper identification, timeout, backoff, and cache policy |
| iTunes | Complementary identity and metadata evidence | Optional adapter; exact capabilities and current terms validated before implementation |
| Spotify | Complementary evidence where available | Optional credentials and capabilities; no assumption of universal or permanent API access |
| Local or user-selected artwork | Trusted editorial image preference after file validation | Preserve locks and source provenance |
| Cover Art Archive | Initial external Release-artwork integration candidate | Resolve provider identifiers, validate redirects and image content, observe provider policy |
| Fanart.tv and TheAudioDB | Candidates for wider Artist and Release artwork coverage | Evaluate access, licensing, attribution, quotas, and actual match quality before committing scope |

MusicBrainz distributes downloadable database snapshots. Its core data, supplementary data, and replication feed have different licensing conditions; the chosen conversion and distribution workflow must identify which data it uses. A local converted snapshot does not erase upstream conditions. [Database downloads](https://musicbrainz.org/doc/MusicBrainz_Database/Download), [data-license distinctions](https://musicbrainz.org/doc/About/Data_License).

The external artwork candidates expose relevant music-image APIs, but that does not establish permission to redistribute every returned image. Preserve source and applicable attribution metadata, support removal, and validate actual usage conditions before shipping an adapter. [Cover Art Archive API](https://musicbrainz.org/doc/Cover_Art_Archive/API), [Fanart.tv API](https://api.fanart.tv/), [TheAudioDB API](https://www.theaudiodb.com/free_music_api).

## 11. Rate limits, caching, and outages

Each adapter defines request concurrency separately from request rate. Administrators can tune both within supported policy. Budgets apply across workers so increasing inbound concurrency does not multiply provider traffic beyond its configured allowance.

Cache normalized, bounded lookup results with provider/version context and positive or negative expiry. Coalesce concurrent identical requests. Handle `Retry-After` and classified transient responses where provided; avoid retrying invalid credentials or unsupported requests indefinitely. Circuit state should surface in admin health with the next retry opportunity.

Provider outages do not block already identified local material from becoming playable. An input that genuinely requires identity evidence can wait in a specific unresolved state, while unrelated input continues. Optional enrichment resumes when the provider recovers.

Refresh a local reference snapshot by building and validating a replacement before switching readers. Record checksum, upstream snapshot date, importer version, schema version, and query compatibility. A broken update must not destroy the current working lookup source. Exact automatic-update behavior is a later operational choice.

Provider raw bodies are not permanent catalog history. Keep only the required structured evidence; temporary diagnostics have explicit retention outside the database when they are files. Keys, authorization headers, and private account details never enter routine logs.

## 12. Metadata precedence and editorial locks

Field selection is explicit and explainable. A user correction or lock prevails over later enrichment. Trusted local and external candidates can fill missing fields or propose improvements according to per-field policy; a provider does not win every field merely because it has a higher global ranking.

Store enough provenance to answer: which source supplied this value, when was it accepted, what policy selected it, and is it locked? Keep superseded details only where needed for reversal or diagnosis. Do not create an unbounded observation warehouse for every refresh.

A reissue date must not replace the canonical original Release date automatically. An external edition title must not rename a canonical Release to `DELUXE` by default. An expanded provider credit list must not create false main Release Artists.

## 13. Optional AI-assisted decisions

AI assistance is optional. `melodee-ai` may use an operator-selected local model or configured remote provider, including the user's existing local setup. The core system must ingest, reconcile, search, and play without an AI dependency.

Invoke a model only for bounded ambiguous cases after deterministic candidate generation. Provide structured evidence, candidate IDs, known conflicts, manual locks, and the requested decision. Require a schema-validated response containing only allowed candidate references, cited input evidence, unresolved conflicts, and an explicit uncertain outcome.

Model output is advisory. It cannot write catalog rows, remove files, invent identifiers, bypass a manual rejection, or authorize a destructive merge alone. Deterministic policy and verified evidence remain responsible for acceptance. Untrusted tags and provider text are data, never instructions for tool use or privilege changes.

Remote requests exclude media bytes, credentials, and private user listening state by default. Administrators control provider selection, data scope, timeout, concurrency, request budget, and cost limits. Failure or refusal produces a normal unresolved result, not a stalled entire pipeline.

Retain compact accepted decisions with model and policy version, evidence references, scope, and review status. A learned interpretation of one ambiguous billing string must not become a universal alias across unrelated Artists. Changes in evidence can invalidate a cached recommendation. No accuracy or latency claim is established by this design.

## 14. Useful logs and review workflow

Every inbound operation must answer: what arrived, what Melodee found, what it reused or added, why, where time was spent, and what action remains. Human terminal output and structured JSON share stable reason codes and correlation identifiers.

Useful fields include operation ID, attempt, source mode, stage, canonical IDs, disposition, reason code, elapsed time, candidate count, resource-wait time, provider retry time, and actionable failure classification. Secret tokens and uncontrolled metadata dumps are excluded. General application logs are not stored in PostgreSQL.

An operation summary distinguishes newly added Tracks, reused audio, preferred upgrades, Release memberships added, ignored unchanged metadata, review cases, failures, and pending cleanup. It must not inflate “Tracks imported” by counting references to existing Tracks.

The review screen presents candidates and evidence with actions to accept an existing identity, create a justified new identity, reject a false candidate, change a credit, select preferred audio, defer, or quarantine. Every resolution records who decided, what changed, and enough context to avoid repeating the same question on the next import.

## 15. Failure cases and completion criteria

| Scenario | Required result |
| --- | --- |
| Same new Artist on many compilation Tracks | One resolved Artist; reused Track credits |
| Two workers import the same new Track | One accepted canonical identity and idempotent memberships |
| Greatest-hits input contains only existing audio | Useful Virtual Release references may be added without copied audio |
| Reissue contains studio delta material | Accepted unique Tracks augment the canonical Release under policy |
| Same title but different live or classical performance | No title-only merge; preserve distinction or review |
| Provider rate limit or outage | Classified deferred enrichment; unrelated local processing continues |
| Model returns an invented or out-of-scope ID | Reject recommendation; no catalog mutation |
| Process crashes between publication and cleanup | Resume cleanup without duplicate identities or lost content |
| Editor rejects a false match | Scoped negative decision prevents repeated automatic suggestion where applicable |

Benchmark discovery-to-playable time by stage and disposition. Report both elapsed and active processing time so queue waits, NAS waits, provider waits, and conversions remain visible. The previous “three times slower” complaint establishes the problem, not a measured replacement SLA. Set numeric budgets only against a documented reference environment and representative workload.

The first working vertical slice must demonstrate duplicate-safe import, playable publication, correct credit search, and a reimport with no duplicate effects. See [Implementation](../IMPLEMENTATION.md), [Acceptance](../ACCEPTANCE.md), and [Validation](../VALIDATION.md).
