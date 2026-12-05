# Melodee — Architecture & Data Flow Diagrams

**Design baseline:** 0.2.0 (November 29, 2026)  
**Diagram companion:** 0.2.0 (November 29, 2026)  
**Status:** Target architecture; not a representation of an implemented system.

This document is a visual companion to the Melodee greenfield design baseline. It describes the ecosystem, Canonical Music Architecture (CMA), authentication, storage, ingestion, playback, query execution, background operations, migration, MQS, and Statistics & Reporting. It is intended for architects, contributors, and coding agents working across the Melodee repositories.

Place this document at `melodee-api/design/MELODEE-DIAGRAMS.md`. It uses Mermaid fenced blocks supported by GitHub Markdown. The diagrams are editable source, not screenshots.

## Reading guide

The accepted decisions in `design/DECISIONS.md`, requirements in `design/PRD.md`, and detailed contracts in `design/SPEC.md` and `design/architecture/` remain authoritative. These diagrams summarize those contracts; a node, arrow, identifier, or illustrative example does not introduce a new accepted decision. Exact schemas, matching thresholds, API endpoint paths, token lifetimes, resource budgets, and library selections remain subject to the validation register.

- **Solid arrows** represent a dependency, request, data flow, or lifecycle transition described by the diagram.
- **Dashed arrows** represent optional integrations, control signals, or asynchronous follow-up, as labeled.
- **Persistent** means authoritative data must survive restart; **derived** means it may be regenerated or evicted under its lifecycle policy.
- **Track** means a canonical playable item, not an occurrence on a Release. **Release Membership** represents its ordered appearance within a Release.
- All binary objects, including audio, images, opaque fingerprints, and protected authentication objects, live outside databases. PostgreSQL holds structured metadata, scalar values, relationships, and references only. This rule has no exceptions.

## Contents

| # | Diagram | View |
|---|---|---|
| 01 | [Ecosystem and repository boundaries](#01-ecosystem-and-repository-boundaries) | System context |
| 02 | [API modular architecture](#02-api-modular-architecture) | Component view |
| 03 | [Canonical Catalog relationships](#03-canonical-catalog-relationships) | Conceptual ER diagram |
| 04 | [Structured Artist Credits and Release ownership](#04-structured-artist-credits-and-release-ownership) | Identity example |
| 05 | [Canonical Release amalgamation](#05-canonical-release-amalgamation) | Reissue reconciliation |
| 06 | [Virtual Releases and shared audio](#06-virtual-releases-and-shared-audio) | Deduplication example |
| 07 | [Inbound to searchable and playable](#07-inbound-to-searchable-and-playable) | End-to-end data flow |
| 08 | [CMA duplicate decision model and AIR](#08-cma-duplicate-decision-model-and-air) | Decision flow |
| 09 | [Concurrent identity resolution](#09-concurrent-identity-resolution) | Sequence diagram |
| 10 | [Local-first metadata and enrichment](#10-local-first-metadata-and-enrichment) | Provider architecture |
| 11 | [Physical Storage Volumes and cache tiers](#11-physical-storage-volumes-and-cache-tiers) | Storage architecture |
| 12 | [Recoverable asset publication and upgrades](#12-recoverable-asset-publication-and-upgrades) | Sequence diagram |
| 13 | [Safe asset lifecycle and reclamation](#13-safe-asset-lifecycle-and-reclamation) | State diagram |
| 14 | [Authentication and authorization boundaries](#14-authentication-and-authorization-boundaries) | Security architecture |
| 15 | [Native application sign-in](#15-native-application-sign-in) | Authorization sequence |
| 16 | [Session renewal during playback](#16-session-renewal-during-playback) | Sequence diagram |
| 17 | [Track streaming, prefetch, and scrobbling](#17-track-streaming-prefetch-and-scrobbling) | Playback sequence |
| 18 | [Artwork delivery for large Release grids](#18-artwork-delivery-for-large-release-grids) | Request and cache flow |
| 19 | [Search, MQL, and Dynamic Playlists](#19-search-mql-and-dynamic-playlists) | Query pipeline |
| 20 | [Playlist import and historical favorite resolution](#20-playlist-import-and-historical-favorite-resolution) | Import flow |
| 21 | [Jobs, concurrency, events, and notifications](#21-jobs-concurrency-events-and-notifications) | Operational control flow |
| 22 | [Deployment and operational data flow](#22-deployment-and-operational-data-flow) | Runtime topology |
| 23 | [Backup and verified recovery](#23-backup-and-verified-recovery) | Recovery workflow |
| 24 | [Legacy migration and production cutover](#24-legacy-migration-and-production-cutover) | Migration lifecycle |
| 25 | [Implementation and qualification sequence](#25-implementation-and-qualification-sequence) | Delivery roadmap |
| 26 | [Mandatory validation and MQS](#26-mandatory-validation-and-mqs) | Quality assessment |
| 27 | [Independent metadata and audio improvement](#27-independent-metadata-and-audio-improvement) | Reconciliation flow |
| 28 | [Reporting by design](#28-reporting-by-design) | Data capture and delivery |
| 29 | [Replay-safe reporting and retention](#29-replay-safe-reporting-and-retention) | Sequence diagram |

---

## 01. Ecosystem and repository boundaries

Four new repositories establish the headless API, independent administrative and authentication websites, and general-purpose CLI. The existing Android and Meloamp applications are retained and adapted. Existing C# and Rust implementations are historical references, not runtime dependencies.

```mermaid
flowchart TB
    subgraph clients["Melodee applications — independent builds and releases"]
        Android["melodee-android-app<br/>Kotlin / Android Auto<br/>Retain and adapt"]
        Desktop["meloamp<br/>React / Electron<br/>Retain and adapt"]
        Admin["melodee-admin-ui<br/>React / Vite / Mantine / React Router v7<br/>New"]
        AuthUI["melodee-auth-ui<br/>Independent account and sign-in website<br/>New"]
        CLI["melodee-cli<br/>General-purpose API client<br/>New"]
    end
    Contract["Versioned native OpenAPI contract"]
    Third["OpenSubsonic and Jellyfin clients"]
    API["melodee-api<br/>Headless Rust service<br/>New"]
    PG[("PostgreSQL<br/>Structured data only")]
    FS["Managed filesystem Storage Volumes<br/>All binary objects"]
    Legacy["Legacy C# and first Rust implementation<br/>Reference and migration sources"]

    Android --> Contract
    Desktop --> Contract
    Admin --> Contract
    AuthUI --> Contract
    CLI --> Contract
    Contract --> API
    Third -->|Protocol adapters| API
    API --> PG
    API --> FS
    Legacy -.->|Selective reuse and controlled migration| API

    classDef newApp fill:#dbeafe,stroke:#2563eb,color:#172554
    classDef retained fill:#dcfce7,stroke:#15803d,color:#14532d
    classDef persistent fill:#fef3c7,stroke:#b45309,color:#78350f
    classDef reference fill:#f3f4f6,stroke:#6b7280,color:#111827
    class Admin,AuthUI,CLI,API newApp
    class Android,Desktop retained
    class PG,FS persistent
    class Legacy reference
```

**Invariants:** No frontend embeds the API or accesses its database. No frontend assets are bundled into the API. The native contract can change for the greenfield design; retained clients are refactored rather than replaced. Compatibility adapters translate their protocols without creating separate Catalogs.

*Authority: D01, D10–D14, D24; `architecture/07-api-and-clients.md`.*

## 02. API modular architecture

A cohesive Rust service owns the business rules. Internal crates separate meaningful responsibilities without requiring independent backend deployments. The depicted component names and grouping are conceptual; final crate splits follow the specification and implementation evidence.

```mermaid
flowchart TB
    Clients["Authorized API consumers"] --> Transport["Native, Admin, Auth and compatibility transports"]
    Transport --> Auth["melodee-auth<br/>Identity, credentials, sessions"]
    Transport --> App["Application services<br/>Authorization and orchestration"]
    Auth -->|Authenticated principal| App

    subgraph service["melodee-api — internal components"]
        App --> CMA["CMA Catalog<br/>Artists, Releases, Tracks and credits"]
        App --> MQL["Search and melodee-mql<br/>Typed query and playlist evaluation"]
        App --> Playback["Playback and listener state<br/>Streams, scrobbles, favorites"]
        App --> Ingest["Inbound reconciliation"]
        App --> Ops["Administrative operations"]
        Ingest --> CMA
        Ingest --> MQS["MQS<br/>Validation and quality assessment"]
        CMA --> MQS
        App --> Reports["Statistics and Reporting"]
        Reports --> DB
        MQS --> DB
        Ingest -.->|Committed outcomes| Reports
        Playback -.->|Accepted listening facts| Reports
        Ingest --> Metadata["melodee-metadata<br/>Evidence and provider adapters"]
        Ingest -.->|Optional advice| AI["melodee-ai<br/>Validated decision recommendations"]
        Ingest --> Storage["melodee-storage<br/>Assets, publication and caching"]
        Playback --> CMA
        Playback --> Storage
        MQL --> CMA
        Ops --> Jobs["melodee-jobs<br/>Scheduling, execution and notifications"]
        CMA -->|Durable follow-up work| Jobs
        Jobs -->|Bounded work| Ingest
        Jobs -->|Bounded enrichment| Metadata
        Jobs -->|Maintenance| Storage
    end

    Auth --> DB[("PostgreSQL<br/>Structured state")]
    CMA --> DB
    MQL --> DB
    Playback --> DB
    Jobs --> DB
    Storage --> DB
    Storage --> Objects["Managed filesystem objects"]
    Auth --> Protected["Protected credential-object storage"]
    Metadata --> Snapshot[("Read-only MusicBrainz-derived DecentDB snapshot")]
    Metadata -.-> Providers["Optional online metadata and artwork"]
    AI -.-> Model["Optional local or remote AI model"]
    Jobs -.-> Notify["In-app / SMTP / Telegram"]
```

Arrows show runtime cooperation, not a prescription for cyclic Cargo dependencies. In particular, the API depends on the authentication crate; the authentication crate must not depend back on the API application crate. Durable effects belong to their owning module, with orchestration through narrow interfaces. PostgreSQL is the initial search backend; a separate search engine is not mandatory.

*Authority: `SPEC.md`; architecture specifications 01–07; D10, D14–D21, D25–D28.*

## 03. Canonical Catalog relationships

CMA separates Track identity, Release ownership, ordered membership, Artist participation, and physical audio. The following conceptual ER diagram shows important cardinalities, **not final DDL**. Public and internal identifiers, indexes, actual table names, additional credit types, and revision models are determined by the detailed schema design.

```mermaid
erDiagram
    ARTIST ||--o{ ARTIST_ALIAS : has
    ARTIST ||--o{ RELEASE : is_main_artist_of
    ARTIST ||--o{ TRACK_ARTIST_CREDIT : receives
    RELEASE ||--o{ RELEASE_MEMBERSHIP : contains
    TRACK ||--o{ RELEASE_MEMBERSHIP : appears_in
    TRACK ||--o{ TRACK_ARTIST_CREDIT : has
    TRACK ||--o| PREFERRED_AUDIO : selects
    MEDIA_ASSET ||--o{ PREFERRED_AUDIO : supplies
    MEDIA_ASSET ||--o{ ASSET_LOCATION : located_at
    STORAGE_VOLUME ||--o{ ASSET_LOCATION : holds
    USER ||--o{ USER_TRACK_STATE : owns
    TRACK ||--o{ USER_TRACK_STATE : refers_to
    USER ||--o{ PLAY_EVENT : reports
    TRACK ||--o{ PLAY_EVENT : concerns
    USER ||--o{ PLAYLIST : owns
    PLAYLIST ||--o{ PLAYLIST_ENTRY : contains
    TRACK ||--o{ PLAYLIST_ENTRY : references

    ARTIST {
        string public_id
        string display_name
        string identity_kind
    }
    RELEASE {
        string public_id
        string main_artist_ref
        string title
        string release_kind
    }
    TRACK {
        string public_id
        string title
        string variant_class
    }
    RELEASE_MEMBERSHIP {
        string release_ref
        string track_ref
        int position
    }
    TRACK_ARTIST_CREDIT {
        string artist_ref
        string track_ref
        string credit_role
    }
    PREFERRED_AUDIO {
        string track_ref
        string asset_ref
        int selection_revision
    }
    USER_TRACK_STATE {
        string user_ref
        string track_ref
        boolean favorite
    }
    MEDIA_ASSET {
        string content_digest
        string mime_type
        int size_bytes
    }
    ASSET_LOCATION {
        string volume_ref
        string relative_path
        string location_revision
    }
```

**Interpretation:** Every published Release has exactly one main Artist; every playable Track has one preferred audio selection. An unavailable or not-yet-playable Track may temporarily lack a usable preferred asset. Multiple Release Memberships never create additional Track identities. `USER_TRACK_STATE` is unique for a User and canonical Track. A static Playlist may repeat a Track intentionally at different positions; a Dynamic Playlist evaluates a saved MQL definition instead of storing its result memberships as authority.

Image ownership, protected objects, external identifiers, redirect histories, and other relations are omitted here for readability. A source of exact bytes may be shared without assuming that byte equality alone establishes all semantic identity relationships.

*Authority: D02–D09, D15–D16, D21–D22, D30; `architecture/01-catalog.md`, `architecture/02-query-and-playlists.md`, `architecture/03-storage-and-media.md`.*

## 04. Structured Artist Credits and Release ownership

Artist billing is source evidence, not a primary key. A featured appearance is a Track-level relationship. Confirmed multi-Artist Releases use the single reserved `Various Artists` system identity; an unresolved credit is not silently assigned to it.

```mermaid
flowchart TB
    Raw["Inbound billing: Elton John ft. Dua Lipa"] --> Parse["Parse candidates and credit roles"]
    Parse --> Resolve["Resolve Artist identities<br/>Evidence, aliases and prior decisions"]
    Resolve --> EJ["Artist: Elton John"]
    Resolve --> DL["Artist: Dua Lipa"]
    EJ -->|Primary credit| T["Canonical Track"]
    DL -->|Featured credit| T
    EJ -->|Exactly one main Release Artist| R["Real Release"]
    R --> M["Ordered Release Membership"]
    M --> T
    EJ --> S["Artist search"]
    DL --> S
    S -->|Same Track ID returned once per result set| T

    subgraph collection["Confirmed multi-Artist collection"]
        VA["Reserved system Artist: Various Artists"]
        VR["Virtual Release"]
        VA -->|Exactly one main Release Artist| VR
        VR --> VMem["Release Membership"]
    end
    VMem --> T
```

The Virtual Release does not imply a `Various Artists` Track Artist Credit. Theater, Original Cast, Soundtrack, and Classical are classifications or credit context rather than additional reserved Artists. Preserve genuine ensemble names and legitimate punctuation; never split `AC/DC` or `Earth, Wind & Fire` merely because of punctuation. Composer and conductor credits remain distinct from performance participation.

*Authority: D06–D08; `architecture/01-catalog.md` sections 2 and 4; `architecture/04-ingestion-and-metadata.md` section 5.*

## 05. Canonical Release amalgamation

An original Release and equivalent reissues contribute to one canonical Release. In this hypothetical example, a later edition contributes three eligible studio Tracks and a preferred audio upgrade. No edition tree is exposed to listeners.

```mermaid
flowchart LR
    Original["Original source<br/>2000 · 10 Tracks"] --> Resolve["CMA Release and Track reconciliation"]
    Deluxe["Later deluxe source<br/>2025 · 13 Tracks"] --> Resolve
    Resolve -->|10 equivalent Tracks| Reuse["Reuse existing canonical Track IDs"]
    Resolve -->|Eligible audio improvement| Upgrade["Select better Media Asset<br/>Preserve Track ID"]
    Resolve -->|3 new eligible studio Tracks| New["Create three canonical Tracks"]
    Resolve -->|Conflicting or uncertain evidence| Review["Hold affected decisions for review"]
    Reuse --> Canonical["One Real Release<br/>Original date 2000<br/>13 accepted Tracks"]
    Upgrade --> Canonical
    New --> Canonical
    Canonical --> Browse["Search and browse<br/>One canonical Release"]
    Canonical -.->|Compact source provenance| Admin["Authorized editorial explanation"]
```

The 13-Track outcome is conditional on confirming the ten equivalent Tracks and accepting the three additional Tracks. Preserve the original order and date by default. Materially distinct live or remix Tracks are not silently collapsed; intentional live Tracks are explicitly labeled `(LIVE)`.

*Authority: D03–D04, D09; `architecture/01-catalog.md` section 3.*

## 06. Virtual Releases and shared audio

A greatest-hits Release retains its title, artwork, date, and ordered memberships. It references existing Tracks and may introduce exclusive Tracks. Its classification does not depend on import order.

```mermaid
flowchart TB
    StudioA["Real Release A"] --> MA["Release Memberships"]
    StudioB["Real Release B"] --> MB["Release Memberships"]
    Hits["Virtual Release: Greatest Hits<br/>18 ordered memberships"] --> VH["Release Memberships"]
    MA --> A["Existing canonical Tracks<br/>Group A"]
    MB --> B["Existing canonical Tracks<br/>Group B"]
    VH --> A
    VH --> B
    VH --> Exclusive["3 exclusive canonical Tracks"]
    A --> AAudio["Existing preferred MP3 assets"]
    B --> BAudio["Existing preferred MP3 assets"]
    Exclusive --> NewAudio["3 new preferred MP3 assets"]
    Favorites["Per-User favorites, ratings and history"] --> A
    Favorites --> B
    Favorites --> Exclusive
    Playlists["Playlist entries"] --> A
    Playlists --> Exclusive
```

If all 15 shared Tracks are already present with sufficient audio quality, only the three exclusive Tracks require new permanent audio. If an input improves a shared Track, the preferred asset can change once for every reference. If the compilation arrives first, preserve the new Tracks and later reconcile original Release memberships to them. A Virtual Release is not a Dynamic Playlist and does not require an existing Real Release for every Track.

*Authority: D03, D05, D08, D22; `architecture/01-catalog.md` sections 2–3.*

## 07. Inbound to searchable and playable

This is the normal end-to-end data path, replacing a chain of unrelated periodic promotion and Catalog insertion jobs. Discovery is prompt where filesystem notifications work and complete through reconciliation polling. Optional enrichment is not a prerequisite for playback.

```mermaid
flowchart TD
    Inbound["Inbound paths<br/>Local or mounted network storage"] --> Discover["Watch and reconcile polling"]
    Discover --> Ready{"Stable and complete input?"}
    Ready -->|Not yet| Wait["Defer and recheck readiness"]
    Wait -.-> Discover
    Ready -->|Yes| Claim["Durable work identity<br/>Acquire ownership and source custody"]
    Claim --> Inspect["Inspect tags, artwork, media properties and hashes"]
    Inspect --> Evidence["Acquire bounded matching evidence<br/>Local Catalog and local metadata first"]
    Evidence --> Resolve["Resolve Artists, Track identities and Release attribution"]
    Resolve --> MQS["MQS: required validation, metadata and audio assessment"]
    MQS --> Decide{"Reconciliation plan accepted?"}
    Decide -->|Uncertain or conflicting| Review["Review queue<br/>Retain affected source and evidence"]
    Review -->|Validated correction| Resolve
    Decide -->|Invalid or excluded| Hold["Explicit reject or quarantine disposition"]
    Decide -->|Yes| Need{"New or upgraded audio needed?"}
    Need -->|No| Reuse["Reuse preferred Media Asset<br/>No unnecessary conversion"]
    Need -->|Yes| MP3{"Already MP3?"}
    MP3 -->|Yes| Preserve["Preserve MP3 without re-encoding"]
    MP3 -->|No| Normalize["Convert with LAME<br/>320 kbps CBR / 48 kHz default"]
    Preserve --> Verify["Verify and publish immutable asset"]
    Normalize --> Verify
    Reuse --> Commit["Commit Catalog changes, reportable effect and durable follow-up<br/>Revalidate ownership and identity decisions"]
    Verify --> Commit
    Commit --> Available["Accepted Tracks searchable and playable"]
    Available --> Cleanup["Apply verified source disposition<br/>Separate idempotent cleanup"]
    Available -.-> Enrich["Optional artwork and metadata enrichment"]
    Available -.-> Pending["Resolve pending imported listener state"]
    Available -.-> Summary["Correlated logs and processing outcome"]
```

**Failure contract:** Source changes invalidate stale plans. Review, failed conversion, and uncertain identity must preserve required source custody. A durable playable reference must never precede verified physical publication. A partially ready Release exposes only ready memberships with accurate status. Historical collection ingestion uses a separately controlled, non-destructive source policy. No external API or AI failure blocks unrelated accepted Tracks.

Measure Time to Playable and Time to Searchable from first discovery of the source generation (readiness delay is separately measured) through actual API availability, and retain stage timings and reason codes. No unvalidated latency targets are asserted here.

*Authority: D17–D20, D25–D26, D30; `architecture/03-storage-and-media.md`, `architecture/04-ingestion-and-metadata.md`.*

## 08. CMA duplicate decision model and AIR

CMA determines what a source contributes before expensive normalization or permanent publication. **Media disposition and Catalog action are separate decisions.** Exact-byte equality, canonical Track equivalence, and Release Membership are three different questions.

```mermaid
flowchart TD
    Input["Incoming source facts"] --> Prior["Check applicable locked decisions and negative matches"]
    Prior --> Candidates["Generate bounded indexed candidates<br/>Hashes, scoped identifiers, metadata and aliases"]
    Candidates --> Compare["Evaluate relevant acoustic fingerprints,<br/>duration, credits and Release context"]
    Compare --> Conflict{"Sufficient non-conflicting evidence?"}
    Conflict -->|Yes| Plan["Produce policy-validated reconciliation plan"]
    Conflict -->|No| Enabled{"AI-Assisted Reconciliation enabled<br/>and applicable?"}
    Enabled -->|Yes| AI["AIR: local or remote model<br/>Bounded evidence and structured recommendation"]
    AI --> Validate["Validate output against schema,<br/>allowed identities, evidence and locks"]
    Validate --> Adequate{"Policy and evidence permit action?"}
    Adequate -->|Yes| Plan
    Adequate -->|No| Review["Human review<br/>Retain affected source"]
    Enabled -->|No| Review
    Review -->|Confirmed decision| Plan

    Plan --> Quality["MQS mandatory validation and independent quality comparison"]
    Quality --> Media{"Media action"}
    Media --> Reuse["Reuse existing asset"]
    Media --> Add["Add new asset"]
    Media --> Upgrade["Upgrade preferred selection"]
    Media --> Hold["Hold or reject with explicit disposition"]
    Quality --> Catalog["Independent Catalog actions<br/>Create or reuse identity, add membership,<br/>correct credit, update unlocked metadata"]
    Reuse --> Result["Commit only validated accepted effects"]
    Add --> Result
    Upgrade --> Result
    Catalog --> Result
    Result --> Knowledge["Compact durable decision evidence<br/>Reuse when still applicable"]
```

MQS applies required validation and deterministic quality comparison only after appropriate identity resolution. Metadata and audio selection are independent; no score authorizes a merge or deletion. AIR is optional and advisory. A model may interpret difficult billing, classify source editions, or explain conflicting evidence, but it cannot invent a canonical identity, override an editorial lock, establish Track equivalence solely by confidence, or directly delete media. A rejected or unresolved audio decision does not automatically authorize all proposed Catalog actions. The final plan must validate and commit only compatible, accepted effects. Model selection (including local inference), evidence thresholds, and prompts are not finalized.

*Authority: D03–D09, D18–D20; `architecture/04-ingestion-and-metadata.md` sections 4–8 and 13.*

## 09. Concurrent identity resolution

Two workers can encounter the same previously unknown Artist at the same time. Both must participate in an authoritative resolve-or-create boundary. The same principle applies to Track and Release decisions with appropriate scopes and evidence.

```mermaid
sequenceDiagram
    participant A as Inbound worker A
    participant B as Inbound worker B
    participant R as CMA resolver
    participant DB as PostgreSQL

    A->>R: Resolve unknown Artist with scoped evidence
    B->>R: Resolve same Artist with compatible evidence
    R->>DB: A acquires scoped resolution coordination
    DB-->>R: A admitted; refresh candidates
    R->>DB: Check existing identity and conflicts
    DB-->>R: No eligible identity
    R->>DB: Commit one Artist and identity binding
    DB-->>R: Canonical Artist ID
    R-->>A: Return canonical Artist ID
    R->>DB: B admitted; refresh candidates after A
    DB-->>R: Existing canonical Artist and evidence
    R->>DB: Validate applicable match and link credit
    DB-->>R: Same canonical Artist ID
    R-->>B: Return same canonical Artist ID

    Note over A,B: Repeated credits within a batch reuse the resolved identity.
    Note over R,DB: Conflicting identity evidence routes to review, not blind name-based merge.
```

The sequence illustrates serialization and fresh lookup, not a final choice of database locking primitive. Do not impose a global unique constraint on normalized Artist names: distinct Artists can genuinely share a name. Evidence conflicts are preserved. No uncoordinated check-then-insert path may create canonical identities. Retry and cancellation cannot duplicate the committed result.

*Authority: D06, D18, D30; `architecture/01-catalog.md` section 6; `architecture/04-ingestion-and-metadata.md` sections 5 and 8.*

## 10. Local-first metadata and enrichment

Metadata helps establish identity or improve presentation. The local MusicBrainz-derived DecentDB snapshot is an independent read-only reference, not a second canonical Catalog or a dataset copied into PostgreSQL.

```mermaid
flowchart TB
    Tags["Embedded metadata and extracted artwork"] --> Evidence["Typed evidence and candidate observations"]
    Local[("Local MusicBrainz-derived<br/>DecentDB snapshot")] --> LocalAdapter["Read-only metadata adapter"]
    LocalAdapter --> Evidence
    Existing["Existing Catalog, validated decisions<br/>and editorial locks"] --> Policy["Field-specific authority and reconciliation policy"]
    Evidence --> Policy
    Policy --> Canonical["Canonical Artist, Release and Track metadata"]
    Canonical --> Playable["Search and playback"]

    Canonical -.->|Only missing or requested enrichment| Jobs["Bounded enrichment jobs"]
    Jobs --> Adapters["Provider adapters<br/>Rates, timeouts, backoff, allowed retention"]
    Adapters -.-> Online["Optional MusicBrainz, iTunes and Spotify"]
    Adapters -.-> Artwork["Artwork candidates<br/>Provider and license qualification required"]
    Online -.->|Permitted selected facts| Policy
    Artwork -.->|Verified image and provenance| Storage["melodee-storage<br/>Filesystem images and derivatives"]
    Storage -->|Image reference only| Canonical
```

Provider-specific requests, caching, retention, and artwork attribution are subject to their terms. The artwork shortlist is not a guarantee of permission to persist every image. An editorial correction or locked value cannot be silently replaced by enrichment. A failed provider is not a reason to halt ordinary playback or unambiguous inbound work.

*Authority: D15, D19–D20; `architecture/04-ingestion-and-metadata.md` sections 10–13.*

## 11. Physical Storage Volumes and cache tiers

One canonical Catalog spans all Storage Volumes. Physical paths and volume placement are invisible to ordinary consumers and are **not** Library-level security boundaries. Local filesystem mounts provide access to NAS/NFS volumes; Melodee does not implement storage network protocols.

```mermaid
flowchart TB
    API["melodee-api"] --> Store["melodee-storage<br/>Authorize via API, resolve and manage objects"]
    API --> DB[("PostgreSQL<br/>Asset IDs, metadata, hashes, references<br/>NO binary objects")]
    Store --> DB
    Store --> Select["Volume registry and placement policy<br/>Health, type, priority, lock, capacity"]
    subgraph authoritative["Authoritative filesystem storage — back up"]
        Audio1["Audio Volume 1<br/>Local disk"]
        Audio2["Audio Volume 2<br/>NAS or NFS mount"]
        Images["Images<br/>Artist, Release, Track, avatar,<br/>Playlist and chart artwork"]
        Secure["Protected objects<br/>Credentials, opaque evidence where needed"]
    end
    Select --> Audio1
    Select --> Audio2
    Select --> Images
    Select --> Secure
    Store --> Stage["Working and review staging<br/>Retain sole surviving source"]
    Store --> Derivatives["Bounded filesystem cache<br/>Thumbnails, temporary transcodes,<br/>generated derivatives"]
    Store --> Memory["Bounded in-process descriptor cache<br/>Only when justified"]
    Audio1 -.-> OS["Operating system filesystem cache"]
    Audio2 -.-> OS
    Images -.-> OS
    Derivatives -.-> OS
    Store -->|Authorized responses| ClientCache["Client cache<br/>Versioned images and temporary playback buffers"]
```

Locked volumes remain readable but do not accept new writes. Validate the mounted volume identity at the actual publication boundary, not just during startup. An unavailable volume does not imply deletion and should not take healthy volumes offline. Keep images and frequently requested derivatives on fast storage where practical. Hash-addressed or asset-ID-based paths, sharding, exact cache budgets, and volume mutation safety require implementation validation. Protected credential objects have stricter access controls and no public media endpoint. Every binary object remains outside databases.

*Authority: D15–D17, D28, D30; `architecture/03-storage-and-media.md`, `architecture/06-auth-and-security.md` section 4.*

## 12. Recoverable asset publication and upgrades

Filesystem publication and PostgreSQL commits are not one atomic transaction. The order of operations prevents a playable reference to bytes that were never made durable. A preferred audio upgrade changes a selection reference, not the Track identity.

```mermaid
sequenceDiagram
    participant W as Authorized ingestion worker
    participant S as melodee-storage
    participant V as Target Storage Volume
    participant DB as PostgreSQL
    participant C as Source custody and cleanup

    W->>DB: Obtain durable operation ownership and expected revisions
    W->>S: Reserve eligible volume and stage required asset
    S->>V: Validate mount identity and write owned temporary file
    S->>V: Verify bytes, media properties and content digest
    S->>V: Publish immutable object with no-clobber semantics
    V-->>S: Verified durable object location
    S-->>W: Asset and location reference
    W->>DB: Revalidate fence, identity and expected revisions
    alt Commit accepted
        W->>DB: Commit asset reference, Track selection and memberships
        DB-->>W: Catalog publication and outbox committed
        W->>C: Schedule verified, idempotent source disposition
        Note over W,DB: Track ID and User Track State remain stable on upgrade.
    else Conflict or failed commit
        DB-->>W: No accepted Catalog changes
        W->>S: Retain recoverable operation or orphan candidate
        Note over S,C: Preserve required source; recover or reclaim only when safe.
    end
```

An immutable published object without a committed reference can be recovered or reclaimed later. Do not remove the source simply because the encoder exited successfully. A cross-volume move uses copy, verify, switch reference, then reclaim; it does not assume atomic rename. The exact durability and fencing mechanisms depend on the qualified local/NFS filesystem behavior.

*Authority: D03, D15–D18; `architecture/03-storage-and-media.md` sections 6–7 and 12; `architecture/04-ingestion-and-metadata.md` section 9.*

## 13. Safe asset lifecycle and reclamation

Removing a Release Membership is not equivalent to deleting a Track's bytes. Reclaim only after verifying all references, pending work, review/recovery holds, active stream pins, and retention requirements. Reclamation and acquisition of new references or pins share an atomic coordination boundary.

```mermaid
stateDiagram-v2
    [*] --> Staged
    Staged --> Available: Verified publication and accepted reference
    Staged --> Held: Interrupted or disputed work
    Held --> Staged: Safe retry with valid ownership
    Held --> Reclaiming: Explicitly eligible abandoned object
    Available --> Available: Acquire or release reference or pin
    Available --> Reclaiming: Atomic eligibility check and exclusive claim
    Reclaiming --> Reclaiming: Retry owned immutable location generation
    Reclaiming --> Reclaimed: Verified deletion and durable acknowledgment
    Reclaimed --> [*]

    note right of Available
        Existing references or active pins block reclaim.
        Playback binds to an immutable asset revision.
    end note
    note right of Reclaiming
        Reject new references and pins to this revision.
        Do not reuse its path while an old delete can act.
        Expired lease alone is not proof of termination.
    end note
```

The state names are conceptual. Recovery from interrupted deletion verifies the exact claimed location generation; it cannot blindly restore availability or overwrite an object targeted by a stale unlink. Any exceptional recovery back to availability requires a separately verified and fenced transition. Clearing the derived cache must never remove authoritative assets or objects required for recovery.

*Authority: D03, D05, D15–D16, D28; `architecture/03-storage-and-media.md` sections 7 and 12.*

## 14. Authentication and authorization boundaries

`melodee-auth` is an embedded Rust authentication component within the headless API. `melodee-auth-ui` is an independent web application available to all users, unlike Melodee Admin. Authentication methods converge on a stable Melodee User; authorization remains an API responsibility.

```mermaid
flowchart TB
    User["Listener, Editor or Administrator"] --> Client["Melodee application or CLI"]
    Client --> AuthUI["Separate Melodee Auth UI<br/>Sign-in, enrollment and recovery"]
    AuthUI -->|HTTPS authentication API| Engine["melodee-auth<br/>Verify credential and establish session"]
    Engine -.->|Optional federation| Google["Google OIDC"]
    Engine -.->|Optional magic-link delivery| Mail["Configured SMTP"]
    Engine --> WebAuthn["WebAuthn / passkey verification<br/>Established security library"]
    Engine --> Accounts[("PostgreSQL<br/>Stable Users, issuer and subject links,<br/>session state and token-verifier digests")]
    Engine --> Protected["Protected filesystem objects<br/>Opaque credential objects and key material"]
    Secrets["Managed deployment secrets"] --> Engine
    Engine --> Principal["Authenticated Melodee principal"]
    Principal --> Policy["API authorization<br/>Roles, scopes and current account status"]
    Policy --> Catalog["Authorized Catalog and playback access"]
    Policy --> State["Authorized User State"]
    Policy --> Admin["Privileged editing and administration"]
    Client -->|Authenticated API request| Policy
    Compat["OpenSubsonic and Jellyfin clients"] --> Adapter["Adapter-specific credential validation"]
    Adapter --> Principal
    Sharing["Recipient with valid public share grant"] --> SharePolicy["Narrow public share authorization"]
    SharePolicy --> Shared["Only authorized shared metadata and media"]
```

Google is optional and authenticates the external identity; it does not grant a Melodee role. Link identities using validated issuer/subject and an authorized account-linking flow, not automatic email equality. Passkeys require a correctly configured relying-party identity and trusted HTTPS origin. Local recovery must work without Google or SMTP. Privileged operations may require fresh stronger proof. No credential objects in PostgreSQL; no reusable secrets in ordinary logs or frontend storage.

Public sharing and compatibility authentication have distinct credential/grant rules. Public sharing is required for production cutover, but the browser surface hosting a recipient experience remains open; it must not be hidden inside `melodee-api` or require the privileged Admin UI. Compatibility authentication needs a proof of concept using real supported clients.

*Authority: D10, D14–D15, D24; `architecture/06-auth-and-security.md`, `architecture/07-api-and-clients.md` sections 8 and 12.*

## 15. Native application sign-in

Android and Meloamp are public clients. The CLI also supports browser authorization, with device authorization for a headless terminal and scoped tokens for unattended automation. This sequence illustrates the proposed authorization-code and PKCE flow through the independently deployed Auth UI.

```mermaid
sequenceDiagram
    actor U as User
    participant N as Native Melodee client
    participant B as System browser / Auth UI
    participant A as melodee-api / melodee-auth
    participant G as Google OIDC (optional)
    participant DB as Account and session state

    U->>N: Select server and sign in
    N->>N: Generate state and PKCE verifier/challenge
    N->>B: Open registered authorization request
    B->>A: Begin bound authorization transaction
    A-->>B: Allowed sign-in methods and challenge
    alt Google sign-in
        B->>G: Authenticate through provider flow
        G-->>B: Redirect to registered callback
        B->>A: Deliver bound provider authorization result
        A->>G: Exchange and validate provider identity
    else Passkey
        A-->>B: WebAuthn challenge
        B->>U: Request local authenticator verification
        U-->>B: Complete verification
        B->>A: Submit assertion
    else Enabled magic-link or recovery flow
        B->>A: Request and complete single-purpose proof
        Note over B,A: Validate expiry, binding and single use.
    end
    A->>DB: Resolve existing account or authorized enrollment
    DB-->>A: Stable User and current status
    A->>DB: Commit authorized one-time grant
    A-->>B: Redirect with code and state to registered callback
    B-->>N: Return to initiating application
    N->>N: Verify returned state
    N->>A: Exchange code with PKCE verifier
    A->>DB: Validate and consume grant atomically
    A-->>N: Melodee access and refresh credentials
    N->>N: Store securely using platform facilities
    N->>A: Request authorized Catalog data
    A-->>N: Canonical Track results
```

The diagram is a logical authorization sequence, not a complete OAuth implementation. Exact callback transport, browser transaction binding, origin/CSRF handling, provider configuration, enrollment, recovery, and one-time grant behavior are security validation work. Native clients must not embed reusable confidential client secrets. The browser Admin UI establishes a secure HttpOnly session cookie under its reviewed origin and CSRF policy rather than persisting bearer tokens in local storage. The CLI device-flow and automation-token mechanisms are additional bounded flows, not a bypass of authentication.

*Authority: D12–D14; `architecture/06-auth-and-security.md` sections 2–7 and 11–14.*

## 16. Session renewal during playback

A listener should not be interrupted by ordinary access-token expiry. Android's optional fingerprint unlock protects local interactive access; it is not a requirement to submit a new fingerprint for every background refresh or Android Auto request. No biometric data is sent to Melodee.

```mermaid
sequenceDiagram
    participant P as Playback and prefetch service
    participant T as Client session manager
    participant API as Melodee API / auth
    participant DB as Session family state

    P->>T: Obtain valid access credential
    T-->>P: Current access credential
    P->>API: Authorize Track stream / range request
    API-->>P: Audio from pinned Media Asset revision
    Note over P,T: Playback continues from available buffered audio.
    par Playback and upcoming requests
        P->>T: Request credential before expiration
    and Proactive session renewal
        T->>API: Refresh using current session credential
        API->>DB: Atomically verify and rotate token family
        alt Valid and authorized refresh
            DB-->>API: Commit new token family state
            API-->>T: New access and refresh credentials
        else Revoked, expired or replay conflict
            DB-->>API: Reject under security policy
            API-->>T: Explicit authentication failure
        end
    end
    alt Refresh succeeded
        T-->>P: Use renewed credential
        P->>API: Authorize subsequent audio request
        API-->>P: Continue playback
    else Transient network failure or required sign-in
        T-->>P: Report recoverable session state
        Note over P,T: Preserve queue and position; retry safely or request sign-in when possible.
    end
```

Client refresh attempts are single-flight per session. Lost refresh responses, concurrent calls, replay detection, and crash recovery require a reviewed protocol; the illustration does not authorize an insecure grace period. New requests always honor revocation and current permissions. The policy for an already-started stream after revocation remains a security validation choice. A session that is deliberately revoked or cannot be renewed is not promised unlimited playback. Fingerprint-based local app unlock must not block a valid background session's ordinary renewal.

*Authority: D12, D14, D17; `architecture/06-auth-and-security.md` sections 7–8; `architecture/07-api-and-clients.md` section 6.*

## 17. Track streaming, prefetch, and scrobbling

Native clients stream preferred stored MP3 directly at its stored quality. On-demand compatibility transcodes are temporary derived assets. Actual listening reports, not file delivery, drive personal history and statistics.

```mermaid
sequenceDiagram
    participant C as Android / Meloamp / compatible client
    participant P as API playback service
    participant Auth as Authorization
    participant Cat as CMA Catalog
    participant S as Storage and derivative cache
    participant F as FFmpeg
    participant H as Central scrobbling service

    C->>P: Request canonical Track audio and optional profile
    P->>Auth: Check session or permitted share grant
    Auth-->>P: Authorized principal / scope
    P->>Cat: Resolve Track and preferred Media Asset revision
    Cat-->>P: Asset selection and context
    P->>S: Acquire protected use of immutable revision
    alt Native direct play or compatible raw request
        S-->>P: Stream preferred MP3 bytes / ranges
    else Supported compatibility transcode requested
        S->>S: Resolve derivative by source revision and profile
        opt Derivative missing
            S->>F: Bounded conversion with playback priority
            F-->>S: Temporary derivative
        end
        S-->>P: Stream derivative
    end
    P-->>C: Authorized audio response
    opt Client prefetches upcoming Tracks
        C->>P: Request upcoming Track bytes
        P-->>C: Authorized temporary playback buffer
        Note over C,P: Fetch and prefetch do not increase play counts.
    end
    opt Actual eligible listening activity reported
        C->>H: Submit stable playback event identity and context
        H->>Auth: Validate reporting principal
        H->>Cat: Resolve canonical Track and permitted Release context
        H->>H: Deduplicate and validate event
        H-->>C: Acknowledge accepted or already-known event
    end
```

The server supports HTTP range requests, backpressure, cancellation, and bounded resource use. Range/resume requests in one playback bind to the same immutable asset revision, including during preferred-audio upgrades. Native Release prefetch and playlist sliding-window prefetch are bounded and temporary; native apps do not offer permanent offline downloads. Client playback engines own queueing and gapless presentation. Compatibility adapters map their scrobbling semantics into one canonical event model. Charts and listening statistics are derived from accepted events and reconciled historical counters, not from requests for artwork or audio bytes.

*Authority: D03, D12, D17, D22, D24–D26; `architecture/03-storage-and-media.md` section 9; `architecture/07-api-and-clients.md` sections 6–8.*

## 18. Artwork delivery for large Release grids

A page containing 100 or more Releases should already include versioned artwork references, allowing each client to reuse cached derivatives and issue efficient concurrent requests. The normal warm path does no image decoding, resizing, directory scanning, or remote provider access.

```mermaid
flowchart TD
    Grid["Client requests page of Releases"] --> API["Authorized paginated Catalog query"]
    API --> Response["Metadata and selected image references<br/>Versioned derivative URLs"]
    Response --> Client{"Matching authorized client cache entry?"}
    Client -->|Fresh| Render["Display correctly sized artwork"]
    Client -->|Missing or requires revalidation| Image["Authorized image request<br/>Asset revision and supported size"]
    Image --> Auth{"Access and cache policy valid?"}
    Auth -->|No| Deny["Deny or return permitted unavailable state"]
    Auth -->|Yes| ETag{"Client validator matches?"}
    ETag -->|Yes| NotModified["304 Not Modified"]
    NotModified --> Render
    ETag -->|No| Cached{"Derivative exists?"}
    Cached -->|Yes| Serve["Stream existing encoded bytes<br/>OS page cache or filesystem"]
    Cached -->|No| Coalesce["Coalesce by asset revision and recipe"]
    Coalesce --> Generate["Bounded derivative generation<br/>Validate size and decoder limits"]
    Generate --> Serve
    Serve --> Store["Store in authorized client cache if allowed"]
    Store --> Render
    Updated["Administrator replaces artwork"] -.->|New asset revision and URL| Response
```

The image reference must be authorized before validation or bytes are returned; a cache hit is not an authorization bypass. Private cache keys include relevant server, account, visibility, and recipe/version information. A fresh locally cached image is not remotely revocable instantaneously, so cache lifetime must reflect sensitivity. The client cancels obsolete image requests when scrolling or navigating. Candidate standard sizes are 64, 128, 256, 512, and 1024 pixels; the final public size contract is not yet fixed. Benchmark 100+ cover bursts under streaming and ingestion load, including cold and warm paths, without inventing measured latency results.

*Authority: D15–D16, D28, D30; `architecture/03-storage-and-media.md` sections 10–11; `architecture/07-api-and-clients.md` sections 5–6.*

## 19. Search, MQL, and Dynamic Playlists

Search is first-class for Artists, Releases, and Tracks. MQL is a server-owned, read-only typed query language, not client-supplied SQL. A Dynamic Playlist is a portable saved MQL definition evaluated in the authorized User's context.

```mermaid
flowchart TB
    Search["Ordinary Catalog search<br/>Title, aliases, Artist participation"] --> SearchPlan["Search normalization and relevance"]
    MQL["MQL expression from Admin, CLI or consumer"] --> Parse["Parse into typed expression"]
    Saved["Dynamic Playlist<br/>Saved MQL, ordering and limit"] --> Parse
    Parse --> Validate{"Known fields, operators<br/>and valid complexity?"}
    Validate -->|No| Error["Typed validation error"]
    Validate -->|Yes| Compile["Parameterized query compilation"]
    SearchPlan --> Context["Authorized query execution context"]
    Compile --> Context
    User["Current User, role and allowed scope"] --> Context
    Context --> Query["Bounded PostgreSQL query<br/>Catalog, credits and permitted User State"]
    Query --> Unique["Deduplicate by canonical entity identity"]
    Unique --> Order["Apply requested ordering, limit and pagination"]
    Order --> Results["Typed results with canonical IDs"]
    Results --> Browse["Search, browse or administrative review"]
    Results --> Dynamic["Dynamic Playlist evaluation"]
    Dynamic --> Mode{"Automatic selection or explicit playback?"}
    Mode -->|Automatic| Auto["Apply automatic-selection policy"]
    Mode -->|Explicit| Queue["Playback selection"]
    Preferences["Personal exclusions, including Christmas Genre"] --> Auto
    Auto --> Queue
```

Automatic playback policies apply where requested or required by the selection mode; explicitly selected Tracks remain available, and ordinary search does not silently exclude disliked Genres. A search for Dua Lipa includes primary, featured, and collaborative participation without duplicating the same Track or claiming ownership of another Artist's Release. Genre assignments use a fixed ID3-derived vocabulary, including Christmas. The chosen PostgreSQL search approach, multilingual quality, MQL grammar, random sampling, and query budgets require validation. An explicit authorized bulk operation may use an MQL selection; the language itself remains read-only.

*Authority: D02, D06–D07, D21–D23, D30; `architecture/02-query-and-playlists.md`, `architecture/07-api-and-clients.md` section 5.*

## 20. Playlist import and historical favorite resolution

This flow serves both ordinary CLI workflows and migration. A concert playlist preserves performer attribution, covers, set order, and intentional repeats. A favorite import resolves the intended canonical Track; it must not create a fake Track just to hold a preference.

```mermaid
flowchart TD
    Inputs["Portable playlist, favorite or listener-state input"] --> API["Authorized API import operation<br/>CLI or other permitted client"]
    API --> Validate["Validate input, scope and source namespace"]
    Validate --> Plan["Resolve existing mappings and bounded CMA candidates"]
    Plan --> Decision{"Sufficient identity evidence?"}
    Decision -->|Confirmed| Matched["Canonical Track mapping"]
    Decision -->|Ambiguous| Review["Report alternatives and request resolution"]
    Decision -->|Unavailable| Pending["Preserve unresolved import item"]
    Review -->|Authorized correction| Plan
    Matched --> Preview["Import preview and disposition report"]
    Pending --> Preview
    Preview --> Apply{"Apply authorized plan?"}
    Apply -->|Dry run| Report["Return report without applying changes"]
    Apply -->|Yes| Commit["Revalidate plan and commit idempotently"]
    Commit --> State["Canonical favorites and ratings<br/>Resolve conflicts with current User State"]
    Commit --> PL["Ordered Playlist entries<br/>Preserve intentional repetitions"]
    Commit --> History["Deduplicated events and reconciled counters"]
    Commit --> Deferred["Durable pending mappings when applicable"]
    NewTracks["Newly published canonical Tracks"] -.->|Trigger re-resolution| Deferred
    Deferred --> Plan
```

Prefer the concert performer’s accepted studio Track when available; never silently substitute the original Artist's version of a cover. Allow authorized explicit substitutions or keep unresolved entries. Distinct source IDs that converge on one Track must not multiply favorites or play counts. User state import and export are API capabilities, with cross-user operations authorized and clear merge/replace semantics. Exact import schemas and command spelling are not fixed by these diagrams.

*Authority: D03, D13, D21–D22; `architecture/02-query-and-playlists.md` sections 5–7; `architecture/08-migration.md` sections 3–8.*

## 21. Jobs, concurrency, events, and notifications

The embedded job engine persists work in PostgreSQL. Administrators control the concurrency of **every job type**, but effective admission also respects shared resources and playback reservations. A job that is waiting for capacity is not the same as a running job.

```mermaid
flowchart TB
    Watch["Inbound discovery and internal events"] --> Queue[("Durable job queue / operation state")]
    Timer["Scheduled maintenance and enrichment"] --> Queue
    Manual["Authorized Admin or CLI job request"] --> Queue
    Admin["Admin runtime settings<br/>Every job type: concurrency, schedule,<br/>priority, timeout and retry policy"] --> Admission["Coordinated admission and ownership"]
    Queue --> Admission
    Admission --> Capacity{"Type, global and resource capacity available?"}
    Capacity -->|No or paused| Wait["Queued / delayed / draining / suspect<br/>Expose reason"]
    Wait -.-> Admission
    Capacity -->|Yes| Claim["Durable claim and applicable reservation"]
    Claim --> Work["Bounded worker execution<br/>Ingestion, CPU, storage, provider or AI work"]
    Playback["Playback and required media requests"] --> Resources["Reserved playback capacity<br/>Shared CPU, DB and I/O budgets"]
    Resources --> Capacity
    Work --> Outcome{"Execution outcome"}
    Outcome -->|Accepted| Commit["Fenced business commit<br/>Transactional outbox when required"]
    Outcome -->|Retryable| Retry["Bounded backoff and valid checkpoint"]
    Retry --> Queue
    Outcome -->|Failed or cancelled| Final["Actionable state and retained source when required"]
    Work -.-> Progress["Coalesced progress / SSE"]
    Progress -.-> UI["Melodee Admin<br/>Reconnect fetches authoritative snapshot"]
    Commit --> Dispatch["Durable event dispatch<br/>Deduplication, acknowledgment and retention"]
    Dispatch --> Followup["Required follow-up jobs"]
    Followup --> Queue
    Dispatch --> Notices["Notification policy<br/>Severity, subscriptions and aggregation"]
    Final --> Notices
    Notices --> InApp["In-app — Core"]
    Notices -.-> SMTP["SMTP — Core"]
    Notices -.-> Telegram["Telegram — Core"]
    Notices -.-> Backlog["Webhooks — backlog only"]
```

Reducing a per-type limit stops excess new claims and drains existing admitted work. Zero pauses new admission for that type. A lease expiring does not prove a subprocess, network request, or blocked filesystem operation has stopped: retain suspect reservations until resource release or safe fencing/isolation is confirmed. Job progress is not an unbounded database event history. Durable outbox work is at least recoverable and must be deduplicated; external delivery cannot promise exactly-once behavior without provider support. SMTP and Telegram are Core but optional to configure; notifications do not expose credentials or private listener data. Webhooks are not required for initial production cutover.

*Authority: D25–D28; `architecture/05-jobs-and-operations.md` sections 2–7.*

## 22. Deployment and operational data flow

The supported starting topology is container-first, with an independently built and deployed headless API, Auth UI, Admin UI, PostgreSQL, and registered filesystem mounts. A same-origin HTTPS reverse proxy is a candidate deployment arrangement. Internal Rust crates are not extra runtime containers.

```mermaid
flowchart TB
    Browser["Browser: sign-in and administration"] --> Proxy["HTTPS reverse proxy"]
    Native["Android, Meloamp, CLI and compatible clients"] --> Proxy
    Proxy -->|Illustrative /auth route| AuthUI["Auth UI container<br/>Static application"]
    Proxy -->|Illustrative /admin route| AdminUI["Admin UI container<br/>Static application"]
    Proxy -->|API and compatibility routes| API["melodee-api container<br/>Headless Rust service"]
    AuthUI -.->|Browser-mediated API calls| Proxy
    AdminUI -.->|Browser-mediated API calls| Proxy
    API --> PG[("PostgreSQL container<br/>Structured authoritative state")]
    API --> Volumes["Explicit Storage Volume mounts<br/>Audio, images, staging and cache"]
    API --> Secrets["Protected credential storage<br/>Mounted deployment secrets"]
    API -.-> Metadata[("Read-only DecentDB metadata snapshot")]
    API -.-> Optional["Configured online metadata, artwork, AI,<br/>Google, SMTP and Telegram"]
    API --> Logs["Structured process logs<br/>External retention"]
    API --> Health["Liveness, readiness and diagnostics"]
    API -.-> Metrics["Prometheus-compatible metrics<br/>Optional collector"]
    API --> Audit["Compact security and administrative audit"]
    Audit --> PG
```

No mandatory Redis, message broker, dedicated identity provider, object-storage server, or separate search engine. No general-purpose application logs or binary objects in PostgreSQL. Bootstrap settings, secrets, and runtime configuration have separate ownership. Routine Admin/CLI configuration goes through authorized API operations. Health distinguishes optional-provider degradation from critical service readiness. Diagnostic exports must be sanitized; the API can offer normal diagnostics while an offline maintenance mechanism covers a failed service. Public-sharing frontend placement remains a validation gate and is intentionally not depicted as an additional decided repository.

*Authority: D10–D16, D19–D20, D24–D30; `architecture/05-jobs-and-operations.md` sections 8–14; `architecture/07-api-and-clients.md` section 12.*

## 23. Backup and verified recovery

A complete backup preserves the relationship between structured database state, authoritative media, protected credential objects, secrets required to restore access, and pending work holding the only surviving source. Derived cache contents are rebuildable. A database dump alone is not a complete Melodee backup.

```mermaid
flowchart TD
    Request["Authorized backup operation"] --> Inventory["Inventory state and authoritative objects"]
    Inventory --> Boundary["Establish consistent backup boundary<br/>Qualified snapshot or controlled write policy"]
    Boundary --> DB["PostgreSQL backup"]
    Boundary --> Audio["Preferred audio and authoritative artwork"]
    Boundary --> Auth["Protected credential objects and required secrets"]
    Boundary --> Custody["Pending source / review / recovery objects<br/>when no other safe copy exists"]
    DB --> Manifest["Backup inventory and integrity manifest"]
    Audio --> Manifest
    Auth --> Manifest
    Custody --> Manifest
    Manifest --> Verify["Check completeness and integrity"]
    Verify --> Restore["Restore into isolated environment"]
    Restore --> Validate["Validate references, media, authentication,<br/>listener state and representative playback"]
    Validate --> Decision{"Restore verification passed?"}
    Decision -->|Yes| Evidence["Record verified recovery evidence"]
    Decision -->|No| Alert["Mark backup verification failed<br/>Report missing or invalid dependencies"]
    Restore -.-> Rebuild["Regenerate disposable caches and derivatives"]
```

Secrets and protected authentication objects must be backed up securely with the same recovery semantics as their authoritative references. Do not recover an earlier credential revision in a way that silently undoes a revocation. Retaining an unverified backup artifact does not establish recoverability. The snapshot implementation, quiescing policy, recovery procedure, and measured recovery objectives require rehearsal on the chosen storage topology.

*Authority: D15–D16, D22, D28; `architecture/03-storage-and-media.md`; `architecture/05-jobs-and-operations.md` sections 11–12; `architecture/06-auth-and-security.md` section 4.*

## 24. Legacy migration and production cutover

The original C# database and historical media remain intact. The approximately 40,000-Track Rust test Catalog is expendable; the roughly 550,000–600,000-Track historical collection is not. Migration must be evidence-preserving, resumable, and independently verified rather than a blind table or filesystem copy.

```mermaid
flowchart TD
    OldDB[("Untouched C# database<br/>Historical authority")] --> Export["Historical listener-state export<br/>Existing export and final delta as needed"]
    OldMedia["Protected historical media collection"] --> Discover["Read-only discovery and controlled ingestion"]
    Test["Existing Rust test corpus<br/>Approximately 40K Tracks"] --> Qualify["Representative CMA, scale and failure qualification"]
    Qualify --> Discover
    Discover --> CMA["CMA canonical ingestion<br/>Resolve and publish accepted unique audio"]
    CMA --> NewCatalog[("New PostgreSQL canonical Catalog")]
    CMA --> NewAssets["New managed Storage Volumes"]
    Export --> Map["Namespaced legacy-to-canonical mapping"]
    NewCatalog --> Map
    Map --> State["Reconcile favorites, ratings, history,<br/>counts and Playlist memberships"]
    Map --> Pending["Report unresolved or conflicting mappings"]
    CMA -.->|New identity available| Pending
    Pending --> Map
    State --> Verify["Rehearse restoration and verify acceptance criteria"]
    NewAssets --> Verify
    NewCatalog --> Verify
    Verify --> Ready{"Production requirements met?"}
    Ready -->|No| Remediate["Correct, retry and retain source"]
    Remediate --> Verify
    Ready -->|Yes| Delta["Controlled cutoff and final state reconciliation"]
    Delta --> Cutover["Switch consumers after validation and authorization"]
    Cutover --> Monitor["Monitor and verify new production service"]
    Monitor -.-> Cleanup["Separate authorized historical cleanup<br/>Not an automatic migration step"]
```

The migration uses the historical export's data rather than adopting its old file format or schema. Multiple legacy copies can map to a single Track. Cumulative play counts and individual events may overlap and must not be added blindly. Pending preferences can be resolved as the Catalog grows. Preserve intentional playlist repetitions. Cutover requires charts, listening statistics, native scrobbling, public sharing, OpenSubsonic and Jellyfin compatibility, and adapted Android/Meloamp clients. Handle listener changes between the initial export and cutoff. Rollback after new writes requires a reviewed state-reconciliation plan; reverting a container is not sufficient. No historical deletion is authorized by this document.

*Authority: D01, D03, D12, D22, D24, D28–D30; `architecture/08-migration.md`, `IMPLEMENTATION.md`.*

## 25. Implementation and qualification sequence

The baseline defines seven dependency-ordered implementation slices. This is a roadmap of validated capabilities, not a schedule or estimate. A later slice cannot be called complete if a dependent validation gate is unresolved.

```mermaid
flowchart TD
    S0["S0 — Foundation and high-risk boundaries<br/>Tooling, MQS/reporting contracts, security and storage proof of concept"]
    S1["S1 — One safe canonical path<br/>Inbound to playback, shared Track, MQS and durable reporting facts"]
    S2["S2 — Reliable ingestion and reconciliation<br/>Operational controls, quality/reporting and Admin workflows"]
    S3["S3 — Production authentication<br/>Adapt retained clients"]
    S4["S4 — MQL, Playlists and portable User State"]
    S5["S5 — Compatibility, sharing and operations<br/>Charts, scrobbling and production requirements"]
    S6["S6 — Scale rehearsal and production cutover"]
    S0 --> S1 --> S2 --> S3 --> S4 --> S5 --> S6
    Rules["Accepted decisions, PRD and SPEC"] --> S0
    Tests["Fast unit tests and focused integration tests<br/>Daily feedback loop"] -.-> S1
    Tests -.-> S2
    Tests -.-> S3
    Tests -.-> S4
    Tests -.-> S5
    Quality["Dedicated contract, security, performance,<br/>load, soak and recovery qualification"] -.-> S6
    Gates["Validation register and acceptance evidence<br/>Gate the dependent work"] -.-> S0
    Gates -.-> S6
```

Fast, isolated unit tests remain the daily development path. Large media fixtures, full-Catalog reconciliation, compatibility verification, load tests, soak tests, and recovery exercises run at dedicated gates, not on every edit. The design's implementation plan and validation register define the precise gate dependencies; the arrows summarize the delivery progression. No dates, durations, or code-completion claims are implied.

*Authority: D01, D12, D24, D28–D30; `IMPLEMENTATION.md`, `ACCEPTANCE.md`, `VALIDATION.md`.*

---

## 26. Mandatory validation and MQS

```mermaid
flowchart TD
    Input[Ready inbound item] --> Inspect[Bounded inspection and source facts]
    Inspect --> Evidence[Tags, filenames, sidecars, Catalog and providers]
    Evidence --> Resolve[CMA identity and contextual resolution]
    Resolve --> Gate{Required facts and valid audio?}
    Gate -->|No| Review[Retain for resolution or review]
    Gate -->|Yes| Assess[Versioned fact masks and scoring]
    Assess --> M[Metadata Quality Score]
    Assess --> A[Audio Quality Score]
    M --> Display[Overall MQS for reporting]
    A --> Display
    Resolve --> Identity[Separate identity status]
    Identity --> Policy[Reconciliation policy]
    M --> Policy
    A --> Policy
    Policy --> Outcome[Validated actions with reasons]
```

Flags represent verified facts, not rankings. Required title limits and membership position constraints, valid audio, published year and resolved credits are enforced independently of score. AIR can suggest interpretation but cannot calculate authoritative quality or approve deletion. See D31–D32, D39–D40 and [MQS](architecture/09-mqs.md).

## 27. Independent metadata and audio improvement

```mermaid
flowchart LR
    Existing[Canonical Track with trusted metadata] --> Match{CMA equivalence established?}
    Incoming[Incoming source with preferable audio evidence] --> Match
    Match -->|Distinct| New[Evaluate distinct Track]
    Match -->|Uncertain| Hold[Review with retained source]
    Match -->|Equivalent| Metadata[Select valid unlocked fields independently]
    Match -->|Equivalent| Audio[Compare audio under same policy and locks]
    Metadata --> Commit[Commit canonical effects]
    Audio --> Prefer{Verified improvement?}
    Prefer -->|No| Retain[Keep preferred Media Asset]
    Prefer -->|Yes| Verify[Normalize if required and verify immutable output]
    Verify --> Commit
    Retain --> Commit
    Commit --> Stable[Same Track ID, favorites, playlists and history]
    Commit --> Facts[Quality and reconciliation facts]
```

The incumbent wins ties; a failed output or stale revision cannot change preferred audio. Memberships and valid metadata may improve with no new audio. Reclamation remains separately authorized and reference-safe. See [MQS](architecture/09-mqs.md).

## 28. Reporting by design

```mermaid
flowchart TB
    Sources[Catalog, MQS, inbound, storage, playback, providers, AIR and jobs] --> Facts[Durable business facts and logical effect IDs]
    Sources --> Counters[Bounded live metrics]
    Sources --> Logs[Structured external logs]
    Facts --> PG[(PostgreSQL structured facts)]
    PG --> Rollup[Replay-safe snapshots and rollups]
    Rollup --> PG
    PG --> Reports[Authorized report API]
    Counters --> Metrics[Metrics endpoint and system health]
    Logs --> Diagnostics[Rotated diagnostics]
    Reports --> Admin[Melodee Admin]
    Reports --> CLI[Melodee CLI]
    Reports --> Personal[Authorized personal reports and Charts]
```

Capture at source beginning in S1; dashboards can arrive later. No database row per cover request, no fabricated historical coverage, no binary objects in databases, and no mandatory external telemetry. See D35–D37 and [Statistics and reporting](architecture/10-statistics-and-reporting.md).

## 29. Replay-safe reporting and retention

```mermaid
sequenceDiagram
    participant W as Inbound or playback worker
    participant DB as PostgreSQL
    participant R as Reporting job
    participant A as Authorized report client
    participant API as Melodee API
    W->>DB: Commit canonical effect and durable outcome with stable ID
    DB-->>W: Commit result
    opt Retry after lost response
        W->>DB: Retry same logical effect ID
        DB-->>W: Existing effect, no duplicate committed count
    end
    R->>DB: Read affected bucket and source facts
    R->>DB: Atomically replace aggregate or checkpoint idempotent update
    A->>API: Request authorized report
    API->>DB: Query permitted facts and aggregate coverage
    DB-->>API: Report values and freshness
    API-->>A: Authorized report with coverage
    opt Late event or correction
        DB->>DB: Mark affected bucket dirty
        R->>DB: Recompute from retained facts
    end
    R->>DB: Verify summary before eligible operational detail expires
```

Business effects survive retries; attempts may legitimately increase. Undated legacy counters do not become dated events. Finalized summaries carry coverage when expired detail prevents full reconstruction. All query and aggregation work respects configured limits. See [Statistics and reporting](architecture/10-statistics-and-reporting.md).

---

## Design authority and maintenance

This companion is based on the November 29, 2026 **Melodee design baseline 0.2.0** and the subsequent confirmation of four greenfield repository boundaries. It is included in the baseline package as a visual companion; the requirements and specifications govern. Consult the following files in `melodee-api/design/` when implementing or updating a diagram:

- `OVERVIEW.md` — product vision and application ownership.
- `DECISIONS.md` — accepted D01–D37 decisions and change control.
- `GLOSSARY.md` — authoritative nomenclature.
- `PRD.md` — numbered product requirements.
- `SPEC.md` — cross-cutting architecture contracts.
- `architecture/01-catalog.md` through `architecture/10-statistics-and-reporting.md` — detailed subsystem specifications.
- `IMPLEMENTATION.md`, `ACCEPTANCE.md`, and `VALIDATION.md` — delivery order, acceptance scenarios, and remaining validation evidence.

Update this document whenever an accepted decision or implementation contract changes the architecture. Preserve native Artist, Release, and Track terminology; translate legacy or third-party protocol terms only at those boundaries. Do not treat diagram examples, component splits, or speculative optimization details as permission to bypass requirements, security gates, or the absolute prohibition on binary objects in databases.
