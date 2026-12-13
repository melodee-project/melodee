# Canonical catalog architecture

**Baseline:** 0.2.0 · 2026-11-29  
**Authority:** The product invariants below formalize the accepted CMA direction. The relational design and transaction contracts are implementation proposals constrained by those invariants; they are not an approved physical schema.

Melodee organizes listening around canonical **Artists**, **Releases**, and **Tracks**. Source collections, reissues, file encodings, and provider metadata supply evidence about those entities. They do not automatically create additional listener-visible identities. A listener who likes a Track must see that preference wherever the Track appears, including a Virtual Release assembled from existing material.

Related documents: [decisions](../DECISIONS.md), [query and playlists](02-query-and-playlists.md), [storage and media](03-storage-and-media.md), [ingestion and metadata](04-ingestion-and-metadata.md), [migration](08-migration.md), [acceptance criteria](../ACCEPTANCE.md), and [validation register](../VALIDATION.md).


MQS integration (0.2.0): Track identity and required published context are validated independently of score. Track number belongs to Release Membership; Release year belongs to the Release. Select metadata and preferred audio independently under field locks. Refer to [MQS](09-mqs.md) for required facts, source authority, compact assessment ownership and the C# inventory mapping. Capture committed canonical identity/membership changes for [reporting](10-statistics-and-reporting.md), without counting retired aliases as active entities.

## 1. Accepted catalog invariants

| Invariant | Required behavior |
| --- | --- |
| Identity belongs to the catalog | A canonical ID persists across physical file moves, quality improvements, metadata corrections, and additional Release memberships. |
| Artist identity is structured | Featuring, duet, and collaboration billing can reference multiple Artists through credits without inventing a composite Artist. |
| A Release has exactly one main Artist | Every published Release references one main Release Artist. A confirmed multi-Artist collection uses the reserved `Various Artists` identity. |
| Track identity is independent of location | The same Track appearing on several Releases does not become several Tracks or require several audio files. |
| Reissues contribute material | Equivalent originals and accepted studio delta Tracks contribute to one canonical Release, rather than creating an edition browser. |
| Virtual Releases are real catalog objects | They have their own identity, artwork, attribution, and ordering while referencing shared Tracks. |
| Listener state follows the Track | Favorites, ratings, dislikes, listening history, and playlist references survive equivalent asset replacement and identity reconciliation. |
| Materially distinct Tracks remain distinct | An intentional live version, remix, alternate performance, or other meaningful variant is not collapsed solely because its title resembles another Track. |
| Corrections override automation | An editor's explicit identity decision or field lock has precedence over subsequent metadata enrichment. |
| No binary objects enter PostgreSQL | Audio, artwork, derivatives, and binary evidence are stored through the storage subsystem. PostgreSQL contains metadata and references only. |

The public model contains no edition hierarchy or Release Group navigation. A source edition identifier may remain as compact provenance for a matching decision; that provenance is administrative information.

## 2. Canonical entities and their boundaries

### 2.1 Artist

An Artist represents an actual credited identity: a person, established group, orchestra, choir, cast ensemble when that ensemble is a meaningful named identity, or another supported credited organization. An Artist can have multiple names and external identifiers. Several real Artists may legitimately share a name.

`Elton John ft. Dua Lipa` is source billing that can resolve to Elton John and Dua Lipa with appropriate Track Artist Credits. It is not itself sufficient evidence of a third Artist. Conversely, punctuation is not proof of collaboration. Names such as `AC/DC` and `Earth, Wind & Fire` must not be mechanically split into fabricated identities.

Parsing produces candidate name segments and roles. Resolution decides which existing Artists those segments denote. Creation occurs only after resolution and conflict checks. These operations must remain separate so that a text parser cannot directly populate the canonical Artist table.

An alias is a name for a particular identity, with scope and evidence. It is not a global instruction that every occurrence of a string denotes the same Artist. Alias matching must consider authoritative identifiers, source context, associated Releases, credited collaborators, and existing negative decisions. Unicode normalization and case folding produce search keys; they do not supply identity proof.

### 2.2 Track

A Track is a canonical independently playable catalog item. It can contain music, speech, an interlude, a movement, an interview, comedy, or other audio. It is not defined by a pathname, Release position, encoded file, or provider identifier.

Each Track has a stable public identity, a display title, relevant descriptive attributes, structured Artist Credits, and a preferred playable Media Asset when available. Track identity does not change when a better accepted asset replaces the current preferred asset. A favorite of the original asset still identifies the same Track after that replacement.

The catalog must support a Track whose only Release membership is a Virtual Release. Exclusive material from a compilation does not require a fabricated studio Release to make the data model valid. Administrative unresolved items may exist in ingestion without being published as playable Tracks.

### 2.3 Release

A Release represents the listener-facing collection Melodee intends to present as one coherent catalog object. Its identity includes a main Artist, title, original date where known, classification, artwork, and an ordered set of Release Memberships.

The main Artist is a required foreign key on the Release, or an equivalent schema constraint that guarantees exactly one value. It is not a list from which clients must choose. Additional release-level credits can describe composers, conductors, producers, or participating ensembles without making them additional main Artists.

A Release Membership relates a Release to a Track and records ordering and legitimate contextual information. Disc and position are presentation data, not Track identity. A membership can retain source provenance, a display-title override when justified, and whether the item is an accepted addition beyond the original sequence. None of those fields creates another Track.

### 2.4 Real and Virtual Releases

Both types use the same membership mechanism and canonical Track references. The distinction describes the collection's purpose, not its implementation or the amount of already-known audio.

A **Real Release** represents an underlying original collection, including its accepted amalgamation of equivalent reissues and eligible additions. A **Virtual Release** represents a collection assembled from Tracks that can belong elsewhere, such as a greatest-hits collection or a soundtrack assembled from existing material. A Virtual Release can also introduce exclusive Tracks.

The classification must not flip merely because the operator imports collections in a different order. A greatest-hits collection imported first remains a Virtual Release even when every Track initially needs new audio. A studio Release imported later references matching existing Tracks as appropriate.

Soundtrack, original cast, classical, and compilation are separate classification dimensions. Some soundtracks contain newly created cohesive material; some reuse existing Tracks. Classification needs evidence and an editor override rather than a single title keyword controlling every downstream decision.

```mermaid
flowchart TD
    AR[Artist] -->|Main attribution| RE[Release]
    AR -->|Structured credit| TC[Track Artist Credit]
    TC --> TR[Track]
    RE --> RM[Release Membership]
    RM --> TR
    TR -->|Preferred reference| MA[Media Asset]
    MA --> SL[Storage Location]
    US[User Track State] --> TR
    PE[Playlist Entry] --> TR
```

This diagram shows identities and relationships. It does not require one table per box or prescribe the public API response shape.

## 3. Identity decisions and source evidence

There are three separate questions in every ingestion decision:

1. **Do these inputs contain identical bytes?** An exact content hash can answer this for the bytes covered by that hash.
2. **Do these inputs represent the same canonical Track?** This requires semantic matching evidence and the catalog's accepted equivalence policy.
3. **Should this Track appear in this Release?** This is a membership decision, even when the audio is an already-known duplicate.

A duplicate audio input can still add useful Release membership, a missing credit, an external identifier, or evidence that an existing attribution is wrong. A single combined `duplicate → discard everything` branch is therefore invalid.

External identifiers are typed and namespaced. An Artist identifier cannot identify a Track; a provider's Release identifier cannot prove Track equivalence. Imported legacy identifiers retain their source-instance namespace. Provider agreement raises confidence but does not bypass known conflicts or editor locks.

Matching should record a compact explanation: candidate identities considered, decisive evidence identifiers or hashes, significant contradictions, applicable policy version, decision, and actor. Avoid storing a full provider response or model transcript on every successful import. Large binary fingerprints or diagnostic files belong outside the database; the database can store references and selected scalar matching metadata.

### 3.1 Track equivalence policy

| Input relationship | Default catalog action | Required distinction |
| --- | --- | --- |
| Identical accepted audio with different source metadata | Reuse Track and asset; reconcile legitimate metadata and memberships | Conflicting identity evidence still requires investigation. |
| Same accepted studio Track in another encoding | Reuse Track; retain the preferred asset according to policy | Bitrate alone does not establish source quality. |
| Equivalent remaster of the same Track | Reuse Track; optionally improve preferred audio | A newer date or a `remastered` label alone is insufficient. |
| Materially different remix or alternate version | Separate Track with explicit distinguishing metadata | Similar fingerprints or titles must not erase the distinction. |
| Intentional live version | Separate Track, visibly identified with `LIVE` | Ordinary studio searches and substitutions must not silently choose it. |
| Same composition performed by another Artist or ensemble | Separate Track | Composition/title equality is not Track identity. |
| Conflicting or insufficient evidence | Hold the disputed decision for review | Publishing an invented certainty is not a valid performance optimization. |

The accepted product policy is that equivalent remasters can improve an existing Track. The precise detection thresholds and acceptable audio differences require validation against a labeled collection before they become automatic rules. The editor must be able to retain a deliberate variant separately even where an automated matcher initially regards it as equivalent.

### 3.2 Canonical Release amalgamation

For an original Release with ten Tracks and a later deluxe input containing those ten plus three genuinely new eligible studio Tracks:

1. Resolve the later input to the canonical Release using Artist, title context, original sequence, identifiers, and other evidence.
2. Resolve the ten repeated items to the existing canonical Tracks.
3. Evaluate whether any of the ten provide a justified preferred-audio improvement.
4. Add the three eligible new Tracks as memberships after the established original sequence, unless an editor has chosen another arrangement.
5. Preserve the canonical Release's original identity, original date, title, and selected artwork by default.
6. Retain enough source-edition provenance to explain the additions and asset decisions to an editor.

The listener sees one Release. The administration UI can explain which source supplied an asset or addition without exposing edition management to ordinary listeners.

A title suffix such as `Deluxe`, `Reissue`, or an anniversary label is matching evidence, not unconditional permission to merge. Two genuinely different collections can share a simplified title. Conversely, a later commercial date does not by itself establish a new canonical Release.

An accepted live or remix delta Track does not become a studio original through amalgamation. Its distinct identity and label remain. The default inclusion policy should favor the studio material the operator wants, while making explicit editorial inclusion possible for exceptional material. The initial automated eligibility matrix remains an implementation validation item.

### 3.3 Greatest-hits behavior

Suppose a Virtual Release contains fifteen already-known Tracks and three exclusive Tracks. The expected result is eighteen ordered memberships, three new canonical Tracks if those exclusives are genuinely new, and only the audio assets needed for those new or improved Tracks.

If the matching original Releases are imported afterward, their memberships reuse the same canonical Tracks. Favorites already applied through the Virtual Release remain visible through the newly imported original Releases. The Virtual Release does not disappear because its exclusive material later becomes available elsewhere.

A source input that supplies only known Tracks can still create or update a useful Virtual Release. Whether an operator chooses to publish that collection is a catalog policy; it must not determine whether duplicate audio copies are retained.

## 4. Attribution for difficult collections

### 4.1 The main Release Artist rule

Every published Release has exactly one main Artist. There are three relevant cases:

- A coherent Artist Release uses that Artist, even when individual Tracks feature guests.
- A meaningful named group, orchestra, or ensemble can be the main Artist where that attribution fits the source and the collection.
- A confirmed multi-Artist collection without one appropriate main Artist uses the reserved **Various Artists** identity.

Various Artists is a system identity with protected semantics. It is not a catch-all for failed matching. An unresolved main attribution remains an ingestion/editorial issue; it must not silently turn into a Various Artists Release merely to satisfy a database constraint.

A system migration may map historical placeholders into this scheme, but the native catalog does not create a `Theater` Artist to represent a content category. Original cast and theater classifications remain metadata. The reserved identity is excluded from ordinary Artist recommendations and identity-creation flows according to explicit API rules.

### 4.2 Credits and search participation

Track Artist Credits contain an Artist reference, a controlled role, presentation order, and optional source billing text. Primary and featured performance credits must support the expected search experience: searching for Dua Lipa returns her own Tracks and Tracks on which she is featured, without making her the main Artist of every containing Release.

Multiple primary Track Artists are valid. They do not violate the one-main-Artist Release rule. Display billing can preserve a familiar joint-credit presentation while canonical IDs remain separate.

Composer, conductor, orchestra, soloist, narrator, and similar roles should remain distinguishable. A classical collection needs those distinctions for correct matching and meaningful search. The initial default search inclusion set for composer-only or producer-only credits requires a documented product decision; explicit role filters must remain available. Do not silently treat every credited role as a featured performance.

## 5. Proposed normalized relational model

The physical schema will be reviewed before implementation. These relationships define the minimum conceptual responsibilities and constraints.

| Relation | Responsibility | Key constraints and access paths |
| --- | --- | --- |
| Artist | Canonical identity and chosen display metadata | Stable public ID; normalized display-name index is non-unique. |
| Artist Alias | Alternative spelling or billing for one Artist | Scoped alias lookup; preserve provenance and negative/conflict context. |
| External Identifier | Typed provider identity mapping | Provider, entity type, identifier, and mapping status; conflicts cannot silently overwrite identity. |
| Track | Canonical playable identity and selected descriptive data | Stable public ID; preferred asset reference; no owning Release required. |
| Track Artist Credit | Artist participation on a Track | Track, Artist, role, presentation order; intentional multiple roles supported. |
| Release | Canonical collection and main attribution | Exactly one required main Artist; type and classification are explicit. |
| Release Credit | Additional contextual Artist participation | Controlled role and order; no second main Artist. |
| Release Membership | Ordered occurrence of a Track on a Release | Unique membership ID and position within its ordering scope; Track repetition is representable. |
| Media Asset | Immutable file identity and technical metadata | Content hash plus algorithm, size, format, reference to validated location. |
| Asset Location | Physical availability on a Storage Volume | Volume and relative path; health does not alter catalog identity. |
| User Track State | Current user preference for a Track | Unique user and canonical Track; provenance sufficient for reconciliation. |
| Listening Event | Accepted playback occurrence | Stable event identity and source namespace; deduplicate retry submissions. |
| Identity Redirect | Merged public identity to surviving identity | Acyclic, type-preserving; resolution cannot form redirect loops. Track merge/split only; the ADR-0074 Artist merge creates no redirect. |
| Editorial Decision | Scoped correction, lock, rejection, merge, or split | Actor, reason, affected identities, version, and compact evidence references. |

Additional relations for taxonomy, artwork, playlists, users, and imports must follow the same separation of identity, relationships, and physical assets. Deliberate searchable projections can be added after measurement, with a clear owner, rebuild procedure, and invalidation rule. They are not a second source of truth.

Do not copy complete Artist metadata onto every credit or complete Track metadata onto every Release Membership. Original source billing text and a contextual display override are valid facts about a relationship; they are not replacement authoritative Artist or Track records.

JSON can represent genuinely structured definitions such as a versioned MQL document or a compact decision explanation. It is not a default substitute for relational keys, foreign-key integrity, or a place to retain unlimited provider payloads. Binary-object storage remains forbidden even when represented as text.

The internal key type, public ID format, index selection, partitioning strategy, and exact search projection are open implementation decisions. They must be assessed against real access patterns and measured database size. The earlier reported database sizes are motivation for this review, not a proven storage budget for the new design.

## 6. Resolution under concurrency

Lookup-before-insert is necessary but insufficient when several workers can inspect the same candidates simultaneously. The implementation must make the resolution and creation decision atomic with respect to competing work in the relevant candidate scope.

A proposed contract is:

1. Normalize and parse an ingestion batch once; collect repeated candidate identities before resolving individual Tracks.
2. Query canonical identities and previously accepted scoped decisions in batches.
3. Resolve authoritative, unambiguous references before name-based candidates.
4. Acquire a short database coordination mechanism for the relevant resolution scope, then repeat the decisive lookup within the transaction.
5. Reuse the accepted identity or create one canonical identity, write required relationships, and record the compact decision atomically.
6. On serialization, uniqueness, or competing-decision conflict, re-read and reconcile rather than creating a fresh provisional Artist for each retry.

The coordination key cannot assert that equal normalized names are equal Artists. It can serialize candidates that might conflict while the resolution policy still permits multiple evidenced same-name Artists. Lock scope and database mechanism require implementation testing; the product constraint is prevention of duplicate identities under concurrent identical ingestion.

The same principle applies to Track and Release creation. A source import's idempotency key and its resolved identities must survive worker retries. One global database lock is not an acceptable default; unrelated work should progress independently.

## 7. Merge, split, and correction semantics

**Track merge and split (ADR-0007).** A Track merge is a catalog operation, not deletion
followed by best-effort reference repair. It must be previewable, authorized,
transactional for database effects, and supported by a durable identity redirect.
Asset cleanup follows the storage lifecycle separately. A Track merge retains a
compact journal so a supported reversal or a later split can restore the affected
references within the documented window; redirects are bounded, type-correct and
loop-free.

A merge plan lists the surviving identity, affected credits and memberships, preference conflicts, playback attribution, playlist entries, share references, and asset decisions. Choosing the oldest row is not a sufficient merge policy. Existing manual decisions and conflicting identifiers can make a superficially identical pair ineligible.

User state consolidation needs field-specific rules. Two positive favorites usually consolidate into one favorite, but a reliable later explicit removal cannot be overwritten by a stale import. A whole-row modification timestamp is not automatically evidence of when every field changed. Cumulative play counters and individual events are different representations and cannot simply be added together.

Playlist occurrences retain their entry IDs and order. If two entries resolve to the same canonical Track after a merge, they remain two entries when the playlist intentionally included both positions. Search and automatic shuffle can deduplicate Tracks; a user-authored ordered playlist must not be silently shortened.

Correction support has two distinct responsibilities:

- **Reverse a recent erroneous merge:** retain a compact operation journal and affected-reference provenance sufficient to restore the state within the documented reversal window.
- **Split an identity later:** assign evidence-backed memberships, credits, assets, and listener state to the corrected identities; preserve unresolved historical attribution for review rather than inventing certainty.

Exact automatic restoration of every downstream change forever would require retaining unbounded history. The design does not promise that. It requires durable canonical redirects, enough provenance for supported correction workflows, an explicit reversal guarantee, and honest handling of ambiguous old state. The retention and split-attribution contract must be fixed before merge functionality ships.

### Administrative Artist merge is a one-way exception (ADR-0074)

The owner-accepted administrative Artist merge is an **explicit exception** to the
redirect-and-reversal model above. It is one-way and audited, not a Track-style
merge:

- the source Artist and every source Release mapped into a target Release are
  **hard-deleted with no identity redirect**; there is no reversal and no split;
- all source-Artist credits, aliases, external IDs, artwork, listener state and
  relationships move to the target, and target metadata/artwork/values win
  conflicts;
- same-title/same-position Tracks are consolidated by preferred-audio quality
  (the loser is merged and retired); different-title position conflicts are
  appended as additions;
- a saved mapping report records the source/target identities, the exact Release
  mapping and the consolidation/addition counts. It is the audit record; the
  deleted source IDs return `404` and clients must refresh stored references.

Do not generalize this exception to Track merge/split, automatic reconciliation or
any other entity. It is recorded in ADR-0074 and is the only Artist-merge
semantics this repository implements.

Redirect resolution must work in native API requests, playlist imports, compatibility adapters, and old shared links where their access grant remains valid. Resolved IDs must be type-correct, loop-free, and path-compressed or otherwise bounded in lookup cost.

## 8. Publication and read consistency

A Track is playable only after its preferred asset has been durably published and verified according to the storage contract. Catalog transactions must not expose a partially written file. If an asset becomes unavailable, the Track identity and listener state remain; the API reports availability separately.

Replacing preferred audio changes a versioned reference. Existing playback uses its pinned immutable asset version, including subsequent range requests in that playback session. New playback can select the new preferred asset. A title edit does not alter bytes or invalidate favorites; an artwork change invalidates the relevant artwork version.

Catalog changes publish bounded invalidation events after commit. Search results, MQL evaluation, Release responses, and cached counts must converge according to an explicit consistency contract. A periodic full rebuild cannot be the normal gate between accepting a Release and making it playable.

## 9. Required acceptance scenarios

The implementation gate must demonstrate these behaviors with synthetic fixtures and a representative labeled sample:

- Simultaneous imports of the same multi-Artist collection do not create one Artist per Track or one Artist per worker.
- Two evidenced same-name Artists remain separate, despite equal normalized search keys.
- A featuring string resolves into structured credits; searching either performance Artist returns the Track once.
- A ten-Track original plus an accepted later three-Track delta produces one canonical Release with the intended sequence.
- Equivalent preferred-audio replacement preserves favorites, ratings, playlist entries, history, and public Track ID.
- A fifteen-plus-three compilation produces eighteen memberships and only the required new or improved assets.
- Import order does not change whether the compilation is Virtual or duplicate Track identities are created.
- A same-title live version, remix, and separate classical performance remain distinct where evidence establishes the distinction.
- A failed or interrupted merge leaves no half-reassigned relationships; subsequent recovery is repeatable.
- A split with ambiguous historic preferences reports that ambiguity and does not silently fabricate attribution.

These scenarios complement the cross-cutting [acceptance criteria](../ACCEPTANCE.md). They define behavior; they do not prescribe a large slow unit-test suite.
