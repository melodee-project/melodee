# API and ecosystem clients

Design baseline 0.2.0 · 2026-11-29 · America/Chicago


Quality and reporting integration (0.2.0): Define authorized native quality/report resources and CLI commands with versioned typed response semantics, coverage, scope, filters and bounded exports. Admin Quality Explorer and Statistics & Reports provide real canonical data; consumer clients see permitted personal summaries. Record event capture contracts before releasing clients; no plays from prefetch or HTTP requests. See [MQS](09-mqs.md) and [Statistics and reporting](10-statistics-and-reporting.md).

## 1. Product boundaries

The accepted ecosystem separates the headless Melodee service from every user interface. Android and Meloamp remain working applications that are refactored for the new contract. Their existing contract does not constrain CMA's identity model, and the redesign does not require rebuilding those applications.

| Component | Accepted responsibility | Technology direction |
| --- | --- | --- |
| `melodee-api` | Catalog, ingestion, media delivery, user state, auth services, jobs, native API, compatibility adapters | Rust and PostgreSQL |
| `melodee-admin-ui` | Administration and editorial work | React, TypeScript, Vite, Mantine, React Router v7 |
| `melodee-auth-ui` | Sign-in, account enrollment, credential/device management, recovery | Separate static web app; shared React/Vite/Mantine foundation proposed |
| `melodee-cli` | General API use, scripting, playlist and state portability, authorized administration | Separate API client; Rust/Clap/Reqwest are candidates |
| `melodee-android-app` | Listening and Android Auto | Retain Kotlin application; refactor contract/auth integration |
| `meloamp` | Cross-platform desktop listening | Retain React/Electron application; refactor contract/auth integration |

These components have independent builds, versioning, and deployment artifacts. Sharing generated contracts and selected design primitives does not require a shared runtime or a monolithic frontend. Repository placement is an implementation organization decision; service and client boundaries are not optional.

The API contains no UI bundle. Protocol redirects and data responses are legitimate API operations; embedding an account page or an administrative application is not. A reverse proxy may route one public origin to separate deployments. The Auth UI must be usable without installing the Admin UI.

The API is a modular monolith. It composes CMA, query, authentication, storage, metadata, and job modules in one service before introducing network boundaries. Axum, Tokio, SQLx, Serde, tracing, and an OpenAPI generator are candidate implementation choices. Pin versions after the validation work; the accepted Rust/PostgreSQL choice does not automatically approve every candidate crate or its future release.

Related: [PRD](../PRD.md), [decisions](../DECISIONS.md), [Catalog](01-catalog.md), [query and playlists](02-query-and-playlists.md), [authentication](06-auth-and-security.md), and [implementation sequence](../IMPLEMENTATION.md).

## 2. One application behavior across transports

Native API routes, OpenSubsonic endpoints, Jellyfin-compatible endpoints, and background jobs call the same application services. The adapters translate request/response formats and protocol expectations. They do not implement their own duplicate matching, favorites table, storage policy, or authorization logic.

For example, marking a Track as liked through Android, an OpenSubsonic client, or the CLI reaches the same canonical `(User, Track)` preference. Importing a playlist from the terminal creates the same ordered playlist entries as an authorized UI edit. A preferred audio upgrade changes media selection for subsequent playback, while the Track identifier and its listener state remain stable.

Application services own transactions and side effects. Transport handlers validate shape, authenticate, invoke the authorized operation, and serialize its result. Database persistence models and provider payloads do not become public DTOs by accident. Shared domain types may be reused where their semantics match; each external protocol still has a deliberate mapping boundary.

## 3. Native contract design

Maintain one versioned OpenAPI contract for the native API. Define the behavioral contract first, generate or validate the service description in CI, and exercise it through the actual Kotlin, TypeScript, and CLI clients. The exact OpenAPI version and generator must pass these client trials. OpenAPI is an interface-description standard; a valid description alone does not prove a generated client handles streaming or authentication correctly. [OpenAPI specification](https://spec.openapis.org/oas/latest.html).

The final native route/version scheme remains to be selected. Examples in these documents describe resource semantics, not deployed routes or a commitment to a particular version number.

| Contract area | Required behavior |
| --- | --- |
| Names | Artist, Release, Track, Credit, Release Membership, Media Asset; one native name for each concept |
| IDs | Opaque stable public identifiers serialized safely across clients; internal database key choice remains private |
| Time | Document units and UTC timestamp representation; preserve partial Release date precision instead of inventing a day |
| Ordering | Explicit order and stable tie-breaker; array position never substitutes for a durable playlist-entry ID |
| Nullability | Distinguish absent, unknown, and explicitly cleared values; do not overload an empty string |
| Mutable resources | Revision or equivalent optimistic concurrency token; rejected stale writes return a recoverable conflict |
| Paging | Bounded page size, documented cursor/snapshot semantics, no unbounded catalog-array response |
| Errors | Stable machine code, useful human detail, correlation ID, field errors where applicable |
| Capabilities | Report supported API/auth/protocol/MQL features and relevant bounds without exposing secrets |
| Long operations | Return an operation reference and observable status; a timeout is not proof that work never started |

String serialization is the proposed public-ID representation. It avoids coupling clients to Rust or database integer ranges and leaves the choice of internal integer keys versus public UUIDs to the schema work. IDs are instance-scoped, not universal music identity. Exports include an origin namespace and matching evidence so another Melodee instance can reconcile them safely.

A Track response provides its canonical identity and essential metadata independently from any Release. Release responses provide ordered memberships referencing those Tracks, plus appropriate Release-level artwork and display context. Client convenience fields must not silently make one membership the only identity a Track can have.

### Track merges, canonical redirects and the Artist-merge exception

For a **Track merge/split** (ADR-0007), reads using a retired identifier
resolve through a bounded canonical redirect map or return an explicit replacement
result. Mutations similarly resolve to the canonical object before applying
authorization and revision checks. Native clients update stored references when
told an identifier has changed. Redirect chains are compressed; cycles are
rejected. A Track merge retains a compact journal and a supported reversal/split
path.

The **administrative Artist merge** (ADR-0074, Accepted) is an explicit,
owner-accepted exception: it is one-way and audited and hard-deletes the source
Artist and absorbed source Releases **with no redirect**. There is no canonical
redirect, no reversal and no split for that operation; old source IDs return
`404`, and the saved merge report is the mapping/audit record. Clients that call
the merge must refresh stored Artist/Release references instead of retrying the
old ID. Do not apply this exception to Track merge/split or to automatic
reconciliation.

An idempotency record binds to the logical operation, actor, and request fingerprint. If a request retries after reconciliation, it must not create a second favorite, playlist entry batch, import, or playback event. Canonical redirect resolution and idempotency validation need a defined order so a legitimate retry remains the same request even when its original identifier is now an alias.

If a previous **Track** merge is split, the service exposes the repaired identities explicitly. It does not pretend that every historic reference can be reassigned perfectly without evidence. The Catalog's correction rules govern which user state and events can be restored automatically. The ADR-0074 Artist merge has no split/reversal path.

## 4. Text, punctuation, and serialization

Preserve the display value of a Track such as `This is "SPECIAL"`. Quotation marks, apostrophes, accented text, Japanese names, emoji, backslashes, and ampersands are data. Do not strip or replace them to compensate for incorrect serialization.

```json
{
  "title": "This is \"SPECIAL\"",
  "entityType": "track"
}
```

JSON generation and parsing use a maintained serializer. Unicode and escaping follow the JSON contract, rather than concatenated strings. [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259.html) defines the format's string and encoding rules. URL query values are encoded with URL libraries; SQL parameters use database bindings; HTML displays use text-safe rendering. A valid value in one context is not reused unescaped in another.

Keep display text, search normalization, and filesystem naming separate. The original title does not become a raw filesystem path or an FFmpeg shell command. A search for a quoted title can use a plain text mode without requiring a listener to understand MQL syntax; an explicitly selected MQL mode applies MQL's own grammar and diagnostic rules.

Cross-client contract fixtures include the original and round-tripped values, not screenshots alone. Test native JSON, compatibility JSON/XML, playlist import/export, notifications, search, and the rendered admin/editor field. A protocol-specific escaping failure is corrected in that adapter rather than by mutating the canonical title.

## 5. Search and personalized results

Native search has explicit Artist, Release, and Track result types. Admin global search actually queries all three and exposes editorial context and status to authorized users. Listener search returns usable Catalog results with their own state. An Artist search includes relevant featured participation through structured credits, without falsely giving a featured Artist main ownership of the Release.

Track results are canonical and distinct even when a Track belongs to several Releases. Favorite state comes from the canonical `(User, Track)` relationship. Result DTOs may show available Release context, but do not repeat the same Track once per membership unless the requested operation is explicitly a Release listing.

Current-user MQL evaluation, excluded genres in automatic playback, and visibility constraints are applied server-side. A client cannot choose another User's identity by substituting a parameter. Capability discovery describes public fields and allowed operators; detailed query plans and hidden metadata remain administrative.

Personalized response caches include User and authorization scope. Shared Catalog summaries can be cached separately from favorites and listening state. A cache implementation must not cause one listener's preferences to appear in another listener's search.

## 6. Playback, prefetch, and media requests

Native clients request the preferred MP3 asset at its stored quality. They prefetch within their own queue and disk budgets; the server does not reduce quality by default. Temporary client playback caches are distinct from a permanent offline-download feature. File locations remain server-internal, and media authorization never accepts an arbitrary filesystem path from a client.

The playback descriptor identifies the selected asset revision and provides the information needed for duration, seeking, media type, and authorized delivery. Subsequent range requests for that playback must remain consistent with its chosen bytes. Replacing the preferred asset while a client is mid-Track must not cause it to splice bytes from two versions. Detailed byte-serving and cache behavior is in [storage and media](03-storage-and-media.md).

Native and compatibility clients may need different authorized media-delivery mechanisms. Where a media stack cannot add the normal authorization header, evaluate a narrowly scoped, revocable grant with defined lifetime and range behavior. A general account bearer token must not be copied into a permanent public media URL for convenience.

Playback is foreground work relative to ingestion and enrichment. Client retry behavior respects server overload responses and bounded backoff; it must not multiply an already congested stream into many parallel requests. Provider API calls, artwork discovery, and metadata reconciliation are never prerequisites for fetching already published audio.

## 7. Scrobbling, listening statistics, and charts

Melodee's native scrobbling records listening in its own service. Last.fm is outside the Core requirement. Listening statistics and charts are required for personal production cutover, and their data contract must exist before clients begin emitting production events.

A playback-session identifier and an event identifier distinguish actual playback from transport activity. A fetched cover, prefetched file, range request, retry, or open Release page is not a play. The proposed event schema records the canonical Track, authorized User, client/session identity, occurrence time, received time, progression or listened duration as relevant, and an event kind. Required fields and units must be pinned before implementation.

Define the qualifying-play rule centrally and test short Tracks, pauses, seeks, replays, skipped Tracks, disconnected clients, and non-musical Tracks. A duration threshold expressed only as a percentage can behave differently for a long spoken Track than a short interlude; this is an explicit product-policy decision. Until resolved, no particular percentage or fixed number of seconds is an approved rule.

Client events are idempotent within their source/session namespace. If a compatibility protocol lacks suitable event IDs, its adapter uses the strongest available correlation and documents the residual ambiguity. A broad “same Track near the same time” deduplication rule must not erase two legitimate listens. Deduplication across multiple clients cannot be claimed exact without shared evidence.

Store accepted listening facts and bounded, rebuildable aggregates with clear retention and provenance. Imported historical counters and imported events are not simply added when they describe overlapping history. Reconciliation and asset upgrades preserve Track attribution. Chart generation explicitly chooses whether Artist aggregation means primary credit, all relevant performance credits, or another declared rule; it must not double a single Track play merely because the Track has multiple Release memberships.

Personal charts respect User privacy. Server-wide statistics require an explicit administrative/public policy. Chart periods define timezone and boundaries, handle late accepted events deterministically, and document whether finalized periods can be recomputed. Export includes enough semantics to preserve meaning on another instance.

## 8. Compatibility adapters

OpenSubsonic and Jellyfin compatibility are explicit deliverables with a published tested feature matrix. “Compatible” means that named client versions complete the required flows. It does not mean implementation of every endpoint or feature of either upstream project.

External protocol nouns and field names remain at the boundary. For example, an external `song`, `album`, or equivalent field maps to a native Track or Release. Those names must not spread into native routes, UI labels, database naming, or generic application services.

| Capability | Required adapter behavior before cutover |
| --- | --- |
| Discovery and authentication | Correct instance identity, declared capabilities, tested credential flow, revocation |
| Catalog browsing | Canonical Artists and Releases; usable Virtual Releases; stable ordered Track memberships |
| Search | Correctly escaped values, relevant credit participation where the protocol permits, stable IDs |
| Preferences | Favorites and supported ratings map to canonical User state |
| Playlists | Correct order and intentional repetition; truthful support for edits and Dynamic Playlist projections |
| Playback | Direct stream, ranges/seeking, correct length/type/validators, client-required transcode behavior |
| Artwork | Supported image requests map to shared stored assets and bounded derivatives |
| Playback reporting | Consistent native listening semantics and documented protocol limits |
| Error handling | Supported protocol errors; unsupported operations fail explicitly |

Some clients or formats assume that one Track has one parent Release. The adapter may need a stable membership-specific external identifier to represent the same canonical Track in multiple Release listings. If so, this is an adapter alias, not a second Catalog Track. Both external IDs resolve to the same canonical favorite and listening state. The mapping must survive restart, pagination, export where supported, and canonical merges; ID construction is versioned and tested.

Alias identity must not depend on a mutable title, position, or ordering. The contract must define which ID and parent/artwork context appear in search, favorites, Release listings, playlists, and single-item lookup. Removing a membership must not strand a retained queue or playlist reference to an otherwise available Track. Define retained aliases/tombstones through merges and splits, and never reuse an old external ID for unrelated content. Playlist-entry identity remains distinct so intentional repeated occurrences survive.

Every fresh alias response projects current canonical user state. Some third-party clients may cache that state under the external alias; real-client qualification must document refresh behavior rather than promise instantaneous client-cache updates. Listening-event idempotency resolves the media alias to the canonical target while preserving event identity: a retry under another alias is one event, and two independent listens remain two events. The exact alias/response policy is part of V07 in the [validation register](../VALIDATION.md).

Dynamic Playlists may appear to a third-party client as an evaluated ordered list. That projection must not silently turn into an editable static definition. State the supported operations and return an appropriate error or offer an explicit copy/snapshot operation.

Do not advertise podcast, lyric, jukebox, or other deferred capabilities merely to satisfy a broad capability response. Use supported compatibility surfaces to express the actual feature set. Authentication constraints and the OpenSubsonic API-key/legacy-token distinction are detailed in [authentication](06-auth-and-security.md).

## 9. Administrative application

Melodee Admin serves administrators and editors. Its starting point is operational status and work requiring attention. Audio preview supports editing and diagnosis; the application is not a replacement consumer player.

The initial navigation must cover real Artist/Release/Track search; duplicate and reconciliation review; ingestion runs and exceptions; editorial metadata and credit corrections; artwork; storage health/capacity; provider health and budgets; job controls; imports and unresolved state; and authorized user/configuration operations. Roles determine which sections and actions are available, and server permissions enforce the same distinction.

Views must explain outcomes. A duplicate review shows candidate identities, evidence, conflicts, affected memberships, and user-state impact. A job view shows status, elapsed and queued time, counts, stable reason codes, and a safe next action. A storage failure identifies the affected volume and whether content is temporarily unavailable. It must not present a generic spinner while hiding a failed dependency.

Bulk changes provide a preview of affected entities and use a revision-bound operation. Editing a stale review cannot silently overwrite a later correction. Destructive operations require their own concrete impact review; routine reversible editing should remain efficient. Job-concurrency changes apply the drain/start semantics in [jobs and operations](05-jobs-and-operations.md).

Use accessible controls, keyboard navigation, consistent terminology, and task-focused forms. Mantine is the accepted component foundation, not a reason to copy a generic dashboard template. Admin/editor capability and operational clarity are the design criteria.

## 10. CLI behavior and portability

`melodee-cli` calls the documented API. It does not open the server database, traverse mounted media, or duplicate reconciliation logic. A separate local maintenance utility distributed with the service handles operations that must run before the API can start, such as bootstrap, migration preflight, or offline recovery.

The general CLI must support search, MQL evaluation, playlist import/export, favorite/state import/export, progress and result retrieval, and authorized job/configuration administration. Human output is readable; machine output has versioned structured formats. Exit codes distinguish success, partial/unresolved results, invalid input, authorization failure, unavailable service, and server failure. Final command names and option spelling are contract work, not already existing commands.

Imports provide dry-run resolution, explicit create/append/replace semantics, source provenance, idempotency, and resumable operation IDs. Interactive resolution is optional; scripts receive a machine-readable unresolved report and do not hang waiting for terminal input. Re-importing the same source cannot append an identical batch repeatedly, while intentionally repeated concert entries remain intact.

A concert playlist can carry performance context such as event, venue, date, and act sections. A list containing a cover performed by the opening act does not authorize silently substituting the original Artist's Track. Resolution follows the performer/context rule in [query and playlists](02-query-and-playlists.md), with ambiguous or unavailable entries reported for a decision.

CLI auth profiles distinguish server instances and Users. Secret input should avoid shell history and accidental command-line exposure. Tokens are stored using an approved local mechanism; a JSON export of playlist/state data does not include authentication credentials or role grants.

## 11. Client refactoring sequence

Preserve working playback, queue, navigation, and platform integration where practical. Replace identity, metadata, and authentication boundaries behind a client adapter layer. Remove assumptions that a favorite belongs to a particular Release copy or that a client must display commercial edition variants.

Android work includes system sign-in, optional local biometric unlock, background refresh, Android Auto, canonical queue identities, featured-Artist results, and full-quality prefetch. Meloamp work includes system-browser authorization, protected main-process credential handling, canonical IDs, search and favorite refresh, and bounded prefetch. Both need account/server cache partitioning and cache cleanup on logout according to the selected policy.

A client renders a Track in context without creating a second preference identity. The same Track appearing in a Release, Virtual Release, search result, and playlist shows the same like state. Optimistic updates converge with server revisions, and updates from another client become visible through a documented refresh or event mechanism.

Events notify clients that state has changed; clients fetch authoritative state when necessary. UI progress can use coalesced SSE messages and a fresh snapshot after reconnect. A missed event must not leave the client permanently unaware of completed ingestion, a merged Track, or a revoked permission.

## 12. Public sharing surface

Public sharing requires both an API capability and a usable recipient experience. Since `melodee-api` is headless and Melodee Admin is privileged, the location of the public share UI must be decided before sharing is implemented. A small separately deployed share web surface is a candidate; this baseline does not invent a mandatory seventh application or hide the page inside the API.

The surface displays only authorized shared metadata, artwork, ordered playable entries, and necessary controls. It provides a meaningful expired/revoked/unavailable state and does not require an account merely to view a valid public share. Its public dependency and caching policy are reviewed with the share grant's threat model.

Before implementation, choose the membership policy for a shared Release, Artist selection, or playlist: a fixed snapshot, a live view, or an explicit choice. Dynamic Playlists need special care because future evaluation can include newly imported material or User-private conditions. A snapshot is the proposed initial default for such shares. Revocation, canonical redirects, explicit removals, and source visibility changes must continue to constrain every media request.

Sharing capability does not imply public User profiles, public listening history, external telemetry, or permission to browse the entire Catalog. Public sharing remains a production-cutover requirement even though this frontend ownership decision is still open.

## 13. Versioning and errors

Publish supported API contract ranges for each first-party client release. Capability checks supplement, rather than replace, incompatible-version detection. A new server reports that an old client needs an update with a clear message; it does not let the client corrupt preferences through an ambiguously changed field.

For native errors, RFC 9457 Problem Details is the proposed envelope. Stable Melodee error codes and correlation IDs can supplement it. Avoid leaking database queries, source paths, provider credentials, or stack traces in a listener response. [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457.html) provides a standard machine-readable error structure; final field conventions belong in the native contract.

Database schema compatibility, server API compatibility, and client version compatibility are separate concerns. Updating a static Admin UI does not run migrations. Rolling back an API binary does not guarantee it can read a newer schema. Release manifests and migration preflight make those boundaries explicit.

## 14. Acceptance and validation

The first complete client slice must sign in, search a quoted/unicode Track title, play preferred audio, mark the Track as liked, find the same Track through another Release, and observe the same preference. A featured-Artist search must return the Track without duplicating it. A subsequent preferred-asset upgrade must preserve its ID, playlists, and history.

For each cutover client, test login/recovery, browse, search, playback/ranges, artwork, favorites, playlist order, scrobbling, and logout/revocation. Test a Virtual Release containing existing and exclusive Tracks. Test concurrent client preference changes and stale editor revisions. Capture failures as contract defects or explicit unsupported behavior, not as metadata edits to make a client accept malformed output.

Remaining implementation decisions are recorded in [validation](../VALIDATION.md): exact contract/generator versions; public-ID representation and merge response; native/compatibility media grants; supported third-party clients and endpoint coverage; qualifying-play and chart attribution rules; share UI ownership and membership policy; and the client compatibility/release policy. See [acceptance criteria](../ACCEPTANCE.md) for release gates.

External specifications and official documentation linked in this file were consulted on 2026-11-28 in the user's America/Chicago timezone. Endpoint names, data examples, and internal module boundaries above describe the intended design, not a claim of an implemented service.
