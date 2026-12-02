# Historical state and Catalog migration


Quality and reporting integration (0.2.0): Map the C# Track field inventory as specified in [MQS](09-mqs.md), preserving meaningful optional/unknown data without duplicating the old schema. Imported technical facts and source hashes carry their actual domain/provenance; reassess only from verified facts or explicitly scheduled inspection. Historical counts without timestamps/duration cannot become dated chart events or listening hours. Mark reporting coverage and migration acquisition separately from new inbound growth; see [Statistics and reporting](10-statistics-and-reporting.md).

## 1. Purpose and source authority

The migration must preserve the value of the existing collection and listener state while allowing the new Catalog to use different identities, relationships, physical layout, and contracts. The current Rust Catalog contains approximately 40,000 test Tracks and may be replaced. The C# database remains intact and the historical collection has not been ingested into this redesign. The already-exported user state is a durable source of migration evidence, not a constraint requiring the new schema to resemble the old one.

**Accepted constraints:** preserve the historical source; reconcile personal state to canonical identities; make import/export a continuing API/CLI capability; keep unresolved items recoverable; use Track terminology. The reconciliation algorithms and import schemas below are design contracts. Exact format versions, matching thresholds, rating scales, and UI conflict choices are validation items.

Read this with [Catalog](01-catalog.md), [query and playlists](02-query-and-playlists.md), [authentication](06-auth-and-security.md), and [the reference analysis](../evidence/REFERENCE-ANALYSIS.md).

## 2. What the supplied export contains

The supplied `legacy-user-state.zip` has a schema-version-1 manifest generated on November 24, 2026 UTC. All 12 declared file checksums and all row counts were verified. It contains three user records, 1,919 Catalog evidence rows, 2,290 entity-state rows, and 1,587 individual Track-play rows. The evidence includes 1,904 Tracks, nine Artists, and six Releases. There are no static playlists, playlist entries, Dynamic Playlist exports, bookmarks, or playback-setting rows in this snapshot.

Of the 2,275 Track-state rows, 1,185 are marked as favorites, spanning 1,183 distinct legacy Track IDs and two users. These counts do not establish the number of distinct canonical favorites: different legacy IDs may converge, while two users liking the same Track remain two personal states. The same data contains 1,180 positive Track ratings and a cumulative Track play-count total of 2,232. The 2,232 summary count and 1,587 individual events must not be simply added.

All exported Track evidence has Artist/title/Release/date/position/duration/file-size/legacy-hash fields. None has a populated `trackMbid`; 1,523 have an Artist MusicBrainz identifier and 930 have a Release MusicBrainz identifier. A Release identifier does not establish which Track identity or interpretation is present. The legacy hash's algorithm and byte domain must be established before comparing it with a new digest.

The users export includes credential material and privilege flags. Ordinary listener-state import must not automatically adopt credentials, administrator roles, account linkage, or account lock state from an arbitrary file. Account mapping is a separately authorized security workflow. The design package contains aggregate analysis only and does not redistribute the original account data.

## 3. Permanent portability model

Imports have a namespace, source instance identifier where known, source schema/version, content digest, actor, target user mapping, requested operation, and stable import-run identity. Each source entity maps through a namespaced legacy/public reference to a canonical target, with evidence, resolution status, and revision.

Conceptual relations include `import_run`, `import_source`, `external_entity_mapping`, `pending_import_item`, and compact application receipts. These are proposed relation roles, not mandatory table spellings. Foreign keys and meaningful uniqueness constraints enforce repeatability. Large raw source archives, attachments, or binary evidence remain managed files, never database payloads. Store only the structured fields needed for reconciliation and user-facing diagnostics.

| Imported content | Required handling |
|---|---|
| Favorite/like state | Canonical per-user state with source mapping and conflict precedence |
| Rating/dislike/pin | Preserve semantics and provenance; validate scale and explicit unset operations |
| Play summary | Retain summary provenance and coverage independently from dated events |
| Individual listening event | Identify repeat delivery without collapsing intentional repeat listens |
| Static playlist | Preserve entry order, intentional repeats, sections, visibility and resolved/unresolved entries |
| Dynamic Playlist | Import a typed, validated MQL definition separately from an evaluated snapshot |
| Bookmark/settings | Preserve supported semantic values; report unsupported values without discarding them silently |
| Account reference | Explicitly map to a Melodee user; no automatic identity linking by display name/email alone |
| Role or credential data | Reject from ordinary state import; handle only in the explicit account migration procedure |

The import API requires permissions for the target user and operation. A user can import their own state within the supported policy. Administrative bulk import can act for other users only with an explicit authorized mapping and audit. A CLI does not bypass these checks.

## 4. Preview, plan, and apply

An import follows a recoverable sequence:

1. Validate the package, manifest, supported schema, bounded archive/content sizes, checksums, and safe member paths. A local importer does not execute content from the archive.
2. Register the source once and identify application receipts scoped to source, target user or playlist, operation intent, and request identity. Report an already-applied identical operation rather than multiplying state. The same source can still be applied to another authorized user or used for a deliberately new playlist.
3. Establish target-user mapping separately from Catalog mapping.
4. Resolve entities against a stable Catalog revision or record the revisions used for each decision.
5. Produce a dry-run plan containing exact matches, accepted inferred matches, new/unresolved references, conflicts, proposed state changes, and unsupported content.
6. Apply the authorized plan in resumable bounded transactions with idempotency receipts. Revalidate changed Catalog/user-state revisions before applying stale decisions.
7. Report counts and per-item outcomes with downloadable diagnostics that omit secrets. Resume interrupted items rather than restarting completed work blindly.

A dry run creates no user-state mutation. It may create a separately identified temporary preview artifact with expiry. Previewing is not permission to silently resolve a conflict against a newer favorite, rating, playlist edit, or account mapping. An apply request references the reviewed plan/revision or deliberately selects a documented conflict policy.

The native import schema must support partial results. One unresolved Track must not erase a playlist or prevent all unambiguous favorites from importing. Pending items retain their source position and metadata so they can resolve after more media is ingested. The user can inspect, override, retry, or abandon them explicitly.

## 5. Identity resolution

Use stronger namespaced evidence first, but always validate its entity type and compatibility. Resolution may use an existing migration mapping, an applicable known provider identifier, verified media evidence, canonical Artist identity, title, duration, Release context, and variant flags. Candidate scoring is an aid; thresholds are calibrated against a representative corpus.

An exact legacy ID is authoritative only inside the source namespace already mapped to this Catalog. A public UUID string from another instance is not automatically the same object. A title and Artist name are useful candidate filters, not proof. A shared original composition, a Release-level ID, or a similar duration alone does not prove canonical Track equivalence.

Resolve compound Artist observations into credits before making Track decisions. Do not create a new Artist for every unresolved Track row. Batch repeated candidates and coordinate creation through the same identity service used by ordinary ingestion. Migration and inbound work must not have separate duplicate-creation rules.

Each match records the decision's evidence scope and revision. A manual negative match prevents that same ambiguous candidate from being repeatedly suggested without new evidence. A correction can redirect mappings and repair applied state through the Catalog reconciliation service. Do not silently rewrite already-resolved legacy IDs to new targets because an enrichment provider later changes a name.

## 6. Favorites and personal state conflicts

One user can have favorite state for the same canonical Track through several historical copies. On initial historical consolidation, positive favorite observations can combine into one positive canonical state. This is not a rule that all imports always win over a more recent explicit unlike.

| Situation | Resolution contract |
|---|---|
| Several legacy IDs with positive favorites resolve to one Track | Produce one favorite for that user/Track; retain source mapping without duplicate state rows |
| A source row has `false` but no field-specific event history | Do not assume it proves a deliberate unlike after another source's positive favorite |
| A reliable later explicit unlike exists | Apply defined event precedence; do not resurrect a favorite through an older snapshot |
| User changed a favorite after a preview | Treat as a revision conflict or preserve the newer local action according to the selected policy |
| Same snapshot is imported again | No duplicate favorite or unexpected state reversal |
| Conflicting ratings lack reliable chronology | Keep a reviewable conflict or an explicitly selected import policy; do not infer from file order |
| A field is unsupported by the new UI | Preserve/export the semantic data or report it as pending/unsupported; do not silently discard it |

A row-wide `updatedAt` timestamp may have changed because of a play count or other field. It is not automatically the time the favorite or rating changed. The parser must distinguish absent fields, defaults, explicit clear/unlike operations, and positive observations where the source format permits it.

Artist and Release state also exists in the supplied export. Its migration cannot be implemented as a Track-only happy path. Preserve the six Artist favorites, one Release favorite, positive Artist/Release ratings, and pinned Release under the same source-aware principles. These are state rows, not evidence that every corresponding UI control must be copied from C# unchanged.

## 7. Listening history and counts

Historical summary counts answer a different question from dated listening events. The supplied 2,232 cumulative Track plays may include plays represented in the 1,587 event rows, earlier plays outside the event window, and counts associated with several legacy copies. Their precise coverage must be characterized before choosing an aggregate formula.

Store imported summaries with source identity, import revision, coverage/watermark when known, and reconciliation status. Store trustworthy individual events with their real timestamps and attribution. Do not fabricate dated events to make a summary count fit a chart. Charts can use dated evidence and explicitly indicate incomplete historical coverage where necessary.

Where overlap is proven, retain a baseline and apply only non-overlapping events/deltas. Where overlap is unknown, retain the competing evidence and a documented conservative policy or review result. Blind `summary + event count`, blind `max(all copies)`, and blind `sum(all copies)` each risk errors and are not acceptable universal rules.

The sample event rows contain user, Track, time, duration, and completed fields, but no explicit event ID. Reimport of the exact package can use a source package digest and stable row/occurrence identity. Deduplicating by a coarse Artist/title/time fingerprint alone can erase legitimate repeated listening. Changed or overlapping exports need an independently validated overlap strategy. Future native clients submit event IDs scoped to user/device/client session so retries are straightforward.

Preferred-audio replacement never resets listening history. A canonical merge updates aggregate attribution without counting the same imported or native event twice. A later split may need reviewed attribution when the historical event did not retain enough source context; the system must not claim certainty it lacks.

## 8. Playlists and MQL import

The supplied archive's playlist-related files are empty. This confirms the need for import capability but does not validate its behavior. Build fixtures covering long set lists, multiple acts, an encore, repeated Tracks, covers, unavailable Tracks, non-ASCII text, conflicting IDs, and private/public visibility before accepting playlist migration.

Each static entry has its own identity. If two different legacy Track IDs merge into one canonical Track, two intentional concert entries still remain two entries. A global uniqueness constraint on `(playlist_id, track_id)` would violate this requirement.

Imports define create, append, and replace explicitly. Repeating a request with the same idempotency identity does not append again. Reusing a source file for a deliberately new playlist is an explicit new operation, not blocked forever by a global file hash. Replacement requires a playlist revision check and preserves a recoverable prior state according to retention policy.

The three supplied MQL examples express current-user favorites, current-user positive ratings, and an any-user positive-rating query. Their old wrapper fields and schema version are examples only. Translate accepted semantics into the new typed field registry; do not carry the old entity noun into native contracts. Cross-user aggregate rating queries need an explicit authorized visibility policy.

An exported Dynamic Playlist definition must identify the MQL/schema version and dependencies on supported fields. Import validation reports unsupported fields with a useful explanation. Importing a definition must not silently substitute a fixed snapshot, or vice versa.

## 9. Existing collection ingestion

Begin with read-only discovery of the historical media. Record source file identity, hashes where needed, metadata, and change detection without rewriting tags, moving files, or deleting duplicates. Normalize/publish into the new managed storage under an explicit capacity plan. Temporary parallel copies during migration are custody/recovery artifacts, not a design requirement to store one audio copy per Release membership.

Capacity planning includes the untouched source, new canonical assets, temporary normalization space, quarantine/review material, backups, and derived cache headroom. Free-space checks occur before allocating work and again before publication; concurrent jobs reserve capacity according to the storage contract.

Ingest representative batches before the whole collection: ordinary studio Releases; several reissues of the same Release; greatest-hits with exclusive Tracks; Various Artists; original cast; classical interpretations; featured credits; quoted/non-Latin titles; damaged input; missing providers; and multi-volume contention. Reconcile historical state incrementally as canonical targets become available.

Historical source cleanup is a separate operational task requiring its own reviewed scope and authorization after verified migration and restore. It is not an automatic consequence of successful test ingestion or this design approval.

## 10. Cutover and recovery

Cutover requires a declared source cutoff and handling of listener changes between the initial export and final switch. Choose either a bounded write freeze/final export or a validated incremental delta import. Running two independently writable services without a reconciliation plan can lose recent favorites or double-count listening.

The final rehearsal must demonstrate source counts, canonical counts, unresolved/conflict counts, state preservation, playlist semantics, client authentication and playback, compatibility clients, public sharing, statistics, and restored backups. Source entity counts and canonical counts are expected to differ after duplicate resolution; success is evidence-preserving reconciliation, not equal row counts.

Keep a checkpoint of the legacy source and the new system before the switch. A return to the old service after new writes requires an explicit treatment of those writes; swapping a container image does not reverse schema or state changes. Document recovery time and data-loss exposure from a rehearsal instead of claiming a zero-loss rollback that has not been designed.

## 11. Acceptance and validation

Required scenarios include repeated identical import, overlapping export, interrupted apply, changed source file, stale preview, user edits during import, ambiguous identity, intentional repeated playlist entries, missing target media, later automatic resolution, conflicting account mappings, credential-field rejection, and a restore followed by retry.

Before production cutover, settle the legacy hash definition, count/event overlap strategy, rating interpretation, final portability schema, account enrollment mapping, playlist fixtures, and final-delta procedure. See [VALIDATION](../VALIDATION.md), [ACCEPTANCE](../ACCEPTANCE.md), and [IMPLEMENTATION](../IMPLEMENTATION.md).

