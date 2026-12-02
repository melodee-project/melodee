# Melodee redesign overview

Melodee will present a coherent personal collection built around **Artists, Releases, and Tracks**. A listener can find a Track, favorite it, add it to a playlist, and encounter the same state wherever that Track appears. Managing sources, reissues, duplicate files, credits, and physical storage is an administrative responsibility.

The restart is justified by a change in the product's foundational identity model, reinforced by concerns about the existing Rust schema, UI, ingestion speed, quoting defects, search, and development feedback time. The existing Rust Catalog contains roughly 40,000 test Tracks and is replaceable. The C# service and database remain the historical source, with roughly 550,000–600,000 Tracks in the collection and user state already exported. These are user-reported system sizes, not a fresh audit of either deployment.

## The listener's model

Angie generally asks whether Melodee has a particular Track by an Artist. She does not want to choose a commercial edition or remember which Release contained the copy she favorited yesterday. The architecture follows that behavior.

Consider a hypothetical Release first issued in 2000 with ten Tracks, reissued in 2025 with the same ten plus three new studio Tracks. Melodee can show one canonical Release under its original identity. The ten originals retain their Track IDs; an accepted remaster can replace their preferred audio; the three eligible additions become new Tracks and Release memberships. A live performance or distinct remix remains a distinct Track when intentionally admitted. The reissue's provenance is administrative evidence, not another default listener-facing Release.

A greatest-hits Release containing fifteen already-owned Tracks and three exclusive Tracks becomes a **Virtual Release**. Its fifteen existing items point to existing canonical Tracks. Only the three genuinely new Tracks require new canonical content. Its order, title, artwork, and identity still exist. A user can favorite an item there and see the same favorite when opening the original Release.

This does not mean every Track with the same title is interchangeable. Covers by different Artists, materially different performances, live versions, remixes, edits, and classical interpretations require evidence and explicit policy. Audio-byte equality, equivalent Track identity, and shared Release membership are three different questions.

## The administrator's model

An administrator should be able to answer: What arrived? Which existing entities did it match? What is new? What was upgraded? What requires review? What is taking time? Which volume or provider is unavailable? What can safely be retried?

Inbound processing therefore becomes one recoverable workflow that inspects, resolves, normalizes only where needed, and publishes. A separate periodic Catalog insertion job must not delay already-accepted content. Duplicate prevention happens during identity resolution and is enforced under concurrent execution. A cleanup report after duplicates have been created is insufficient.

Artist credit strings are observations, not identity keys. `Elton John ft. Dua Lipa` describes a relationship involving two Artists. Search for Dua Lipa returns accepted Tracks featuring her as well as her primary Tracks. It does not create a composite Artist or assign her ownership of every Release containing a featured appearance.

Administrative search must really search Artists, Releases, and Tracks. The admin portal is for administrators and editors, with appropriate capabilities enforced by the API. Listening, browsing, and personal playlists belong to the consumer applications and general-use API/CLI.

## Quality and reporting from day one

MQS complements CMA. CMA establishes whether two inputs represent the same Track; MQS evaluates mandatory validation, quality of selected metadata and suitability of audio independently. A later equivalent input can upgrade preferred audio while the canonical Track retains better existing metadata. Compact flags preserve evidence; scores follow a versioned deterministic policy. The Catalog itself supplies validated metadata when applicable. A score never authorizes identity merging or deletion by itself.

Statistics and Reporting capture the facts needed for historical Catalog growth, processing bottlenecks, duplicate avoidance, quality, listening, storage and operational reports from the first implementation slice. Counts use canonical identity and explicit grain. Business outcomes and useful aggregate history belong in PostgreSQL as structured facts; high-frequency metrics and diagnostic logs have separate bounded lifecycles. The Admin UI and CLI expose reports, while personal reports respect authorization. No mandatory usage telemetry. See [MQS](architecture/09-mqs.md) and [Statistics and reporting](architecture/10-statistics-and-reporting.md).

## The ecosystem

| Component | Direction | Responsibility |
|---|---|---|
| `melodee-api` | Greenfield Rust and PostgreSQL | Headless domain service, native API, compatibility adapters, embedded background work |
| `melodee-admin-ui` | React, TypeScript, Vite, Mantine, React Router v7 | Administration, editing, reconciliation, search, operations |
| `melodee-auth-ui` | Separate web application | Shared sign-in and account/device management; independent of admin UI deployment |
| `melodee-cli` | General-use API client | Terminal search, playlists, user-state portability, authorized administration |
| `melodee-android-app` | Retain Kotlin application | Refactor API and authentication while retaining working playback and Android Auto |
| `meloamp` | Retain React/Electron application | Refactor API and authentication while retaining working desktop playback |

The API is a modular monolith. Authentication, storage, metadata, jobs, query, and Catalog logic have explicit internal boundaries. They do not each require separate network services. The `melodee-auth` crate belongs to the API implementation; the auth UI is separately deployed. Dependencies flow from the application into reusable domain crates, not back from those crates into the application.

Rust, PostgreSQL, and the selected admin stack are baseline choices. Candidate Rust crates, exact versions, ID types, and particular implementation mechanisms require validation. Independent application builds and deployments do not require a broad microservices architecture or an operational dependency on Redis, a broker, an external identity platform, or an AI provider.

## Storage and audio

Melodee has one Catalog and multiple **Storage Volumes** representing physical paths, including NAS and NFS mounts. They do not divide listeners into separate Catalogs. The application uses operating-system mounts and must detect missing or wrong mounts before writing. Metadata and identity changes must not require renaming a media tree.

**No binary objects are stored in any Melodee database, ever.** Filesystem-managed audio, original artwork, thumbnails, avatars, playlist/chart artwork, and other binary objects are referenced by metadata. Encoding a binary object into a text or JSON field does not satisfy the rule.

The accepted default converts non-MP3 audio to MP3 using libmp3lame at **320 kbps CBR and 48 kHz**. Existing MP3 is preserved without re-encoding. This corrects the earlier VBR description; a higher target bitrate or sample rate does not recover information absent from the source. Native clients play the preferred asset at its stored quality. Requested compatibility transcoding produces a bounded derived cache and never replaces preferred audio.

Artwork has its own fast path. A page requesting 100 or more covers must not trigger on-demand provider lookup, repeated database scans, or image resizing for every warm request. Standard variants, immutable asset revisions, caching, authorization-aware delivery, and contention testing make this a measurable architecture concern.

## Authentication and continuity

The direction is native, narrowly scoped authentication inside `melodee-auth`, using established protocol and cryptographic libraries. Google sign-in, passkeys, magic links, device sessions, and recovery share a stable Melodee user identity. Google subject identifiers, not an email-string match, determine an established provider link.

Biometric convenience on Android must coexist with background playback and Android Auto. Local biometric unlocking and remote authentication are separate concerns. Browser sessions, native client authorization, automation tokens, and protocol compatibility credentials need explicit designs; one credential mechanism should not be stretched across all of them.

The existing OpenSubsonic and Jellyfin clients are a significant early gate. Native passwordless flows do not automatically work with clients expecting their protocols' login mechanisms. The compatibility credential matrix must be demonstrated before the authentication foundation is considered complete.

## Query, playlists, and historical state

MQL is a first-class server capability. Every Dynamic Playlist stores a validated MQL definition. The server owns the field registry, parser, authorization rules, and query execution. Personalized fields evaluate for the authorized requesting user. Shared definitions must not leak another user's private preferences or listening history.

Static playlists preserve deliberate order and repeated entries. Concert playlists can include opening acts, a main act, covers, and set sections. Importing a set list should select the intended Artist's available studio Track where appropriate; it must not silently substitute another Artist or a live Track.

User-state import/export is a permanent API and CLI capability, not a one-time throwaway script. Legacy IDs map to canonical entities using evidence. Favorites reconcile into one state per user and canonical Track. Unmatched entries remain pending. Play counters and detailed events are reconciled with source provenance to avoid double-counting. The supplied export contains no static playlist rows, so playlist migration needs additional synthetic and user-provided examples before release qualification.

## Operations are part of Core

Durable jobs use PostgreSQL and recover after restarts. Administrators control concurrency for every job type; global and resource-specific bounds still protect streaming, database capacity, disks, NAS links, conversion workers, and providers. Lowering a limit drains running work safely. Pausing stops new claims without interrupting a committed publication halfway through.

In-app notifications, SMTP, and **Telegram are Core**. **Webhooks are backlog**. Notifications should report actionable failures and useful summaries, with grouping and rate controls. General application logs go to the logging system rather than PostgreSQL; compact audit and job metadata have a defined retention policy.

Backup, restore, secrets, configuration, health, observability, upgrades, and recovery procedures are release requirements. A backup must include authoritative objects and any pending work holding the only retained source. A database backup alone cannot restore the collection.

## What completes the redesign

The first end-to-end slice proves one identity, safe ingestion, direct playback, and stable listener state. Production cutover requires more: the existing Android and Meloamp applications, MQL and playlists, historical state reconciliation, charts and listening statistics, native scrobbling, public sharing, OpenSubsonic, Jellyfin, operational recovery, and realistic scale testing.

The project does not require complete feature parity with every legacy module before release. Last.fm integration, Webhooks, and other deferred features remain a visible backlog. Everyday unit tests remain small and fast; integration, media, security, load, and soak tests run in appropriate separate gates.

The [implementation plan](IMPLEMENTATION.md) turns these outcomes into dependency-ordered slices. The [validation register](VALIDATION.md) names the decisions that still require proof without reopening the fundamental product model.

