# Storage, media, and delivery

**Baseline:** 0.2.0 · 2026-11-29 · America/Chicago  
**Status:** Accepted product constraints; implementation contracts below are the proposed engineering baseline. Performance budgets and dependency versions require the validation recorded in [Validation](../VALIDATION.md).


Quality and reporting integration (0.2.0): Retain compact verified source encoding/lineage separately from stored MP3 facts. A normalization result is validated under MQS before preferred reference switch; an identical or equivalent source may improve metadata without publishing another audio file. Count actual bytes by unique assets and physical reclamation only after verification; estimated avoided normalized storage is explicitly separate. See [MQS](09-mqs.md) and [reporting](10-statistics-and-reporting.md).

## 1. Purpose and ownership

`melodee-storage` owns physical media placement, lookup, publication, verification, derivatives, and reclamation. `melodee-api` owns authorization and exposes media through stable catalog identities. Artists, Releases, Tracks, playlists, and users reference media through metadata relationships; their names never determine file identity.

The operating model is **one Catalog with multiple physical Storage Volumes**. A volume is a capacity and availability boundary. It is not a separate listener library, membership list, or authorization domain. A Track imported through one inbound location must match an existing Track on any registered volume.

The host operating system mounts local disks, NAS, NFS, or other supported filesystems. Containers receive explicit mount paths. Melodee does not implement NFS or SMB clients. Changing a mount path must not change canonical Artist, Release, or Track IDs.

## 2. Nonnegotiable database boundary

**Binary objects must never be stored in PostgreSQL. There are no exceptions.** This applies to original and derived audio, artwork, thumbnails, avatars, playlist and chart images, uploaded attachments, compressed files, binary caches, and serialized binary payloads. `BYTEA`, PostgreSQL large objects, and encoded file bodies in text or JSON are forbidden storage mechanisms. Base64 does not make a binary object acceptable database content.

PostgreSQL may contain semantic metadata: object identity, location reference, content hash, media type, size, dimensions, duration, codec properties, relationship, generation version, and lifecycle state. Structured textual business data must remain bounded and queryable; a generic JSON column is not permission to put arbitrary provider responses or media into the database.

Schema review, migration checks, application payload review, and acceptance tests enforce the boundary together. A type check alone cannot detect encoded files hidden in text. Any library that requires a persistent opaque binary object must use approved file storage or be replaced. This rule is not an implementation tradeoff to reopen.

## 3. Storage classes

| Class | Examples | Lifecycle and protection |
| --- | --- | --- |
| Authoritative media | Preferred Track audio; original or administrator-selected images; user uploads | Included in backup; reclaimed only when no durable reference, hold, or active use remains |
| Protected authentication objects | Immutable credential, opaque passkey/library-state, and cryptographic key object revisions required by authentication | Authoritative filesystem objects with stricter access; no ordinary media serving or cache; backup and restore exact revisions with their database references |
| Derived media | Artwork sizes; request-specific transcodes; reproducible chart renders | Bounded cache; disposable only when the authoritative inputs and generation recipe remain recoverable |
| Working media | Inbound custody; incomplete conversions; pending publication; review quarantine | Owned by a durable operation; recovery and retention depend on whether it is the only copy |
| External reference data | Operator-provided MusicBrainz snapshot and its local indexes | Separate provider lifecycle; replacement must preserve a functioning snapshot until the new one validates |

A user-uploaded chart image is authoritative even though another chart image could be generated. An unresolved inbound file may be the only surviving copy and is not automatically disposable. Classification follows recoverability, not folder name.

Protected authentication objects follow the revision, concurrency, and recovery contract in [Authentication](06-auth-and-security.md). Their authoritative classification does not grant access through media endpoints or derivative caches, and recovery must not substitute an older object revision for the one selected by restored database state.

Audio capacity may reside on NAS while images and derived caches use local SSD. This is a placement policy, not a requirement that every installation have both. An initial installation must work with one suitable filesystem and PostgreSQL.

## 4. Volume registration and health

Proposed volume metadata includes a stable ID, display name, container-visible root, accepted storage classes, placement priority, enabled state, write lock, minimum free capacity, and a marker identifying the expected mounted storage. Secrets and network credentials belong to host or secret configuration, not volume records.

Separate configured intent from observed health:

| State or control | Meaning |
| --- | --- |
| Enabled | Eligible for the configured operations; disabling does not erase references |
| Write locked | Existing content remains readable; new placement and moves into the volume stop |
| Healthy | Expected marker, permissions, and bounded health checks succeed |
| Degraded | Some operations fail or exceed the operating budget; restrict affected work |
| Missing or wrong mount | Expected marker is absent or mismatched; reject writes and preserve catalog references |
| Full or below reserve | Stop new allocation; retain reads and cleanup operations that are safe |

The API must never create a plausible media tree in an empty mountpoint after a NAS disappears. An earlier successful marker check is insufficient: the mount can disappear or be replaced before the later write. Each operation must be anchored to the verified volume root and mount identity, with descendant resolution constrained to that root. It must not reopen an unchecked absolute pathname or implicitly create a missing root, marker, or fallback tree. Symlink traversal and path replacement must not redirect placement outside the verified location.

The implementation must establish and validate the exact anchoring and revalidation mechanism for each supported filesystem and container mount environment. A root handle, mount identity, marker, and no-follow resolution may contribute to that mechanism; no single portable syscall sequence is asserted to solve every NFS failure mode. If identity cannot be established or changes during an operation, fail the affected operation, preserve source custody, and reconcile the volume before retry. Re-registering or changing a root is an administrative operation, not automatic error recovery. A volume that is unavailable does not cause automatic Track deletion, disappearance of favorites, or bulk removal from playlists.

Read failures should identify the affected volume to an administrator while presenting a stable unavailable-media error to consumers. Healthy volumes continue serving. Per-volume work limits prevent a slow NAS from occupying all ingestion capacity.

An async deadline alone is not proof that an underlying filesystem operation has stopped. The implementation must qualify bounded blocking workers, process isolation where necessary, mount behavior, and recovery after stalled network I/O. A timed-out worker must not later publish under an expired lease.

## 5. Asset identity and layout

The proposed layout uses immutable, hash-sharded object paths beneath a registered root. Exact hash algorithm, shard depth, and suffix conventions are validation decisions. Content digests are textual metadata in PostgreSQL; media bytes stay on disk.

Logical relationships remain separate:

| Relationship | Required behavior |
| --- | --- |
| Track → preferred audio asset | One active preferred asset selection per playable Track; immutable selection revision |
| Asset → physical location | Explicit volume and relative path, verified byte count and digest |
| Release Membership → Track | No copied audio; membership changes do not relocate files |
| Entity artwork selection → image asset | Artist, Release, Track, playlist, user, or chart can select suitable artwork |
| Derivative → source and recipe | Key includes source revision and complete transformation profile |

Physical byte equality and Track identity are different questions. A digest may deduplicate identical bytes without proving that two catalog entities should merge. Conversely, equivalent Track audio may have different bytes because of tags, encoding, or an accepted remaster. Catalog decisions remain in CMA.

Do not encode display titles in authoritative paths. A Track named `This is "SPECIAL"` must work without shell quoting or pathname reconstruction in consumers. Names remain Unicode metadata; storage paths are controlled identifiers.

## 6. Publication across the database and filesystem

PostgreSQL and mounted filesystems do not share one application transaction. Publication must be a recoverable protocol with explicit checkpoints:

1. Acquire a durable operation identity and a valid work lease. Reserve enough destination capacity, including overhead, without treating a free-space sample as a guarantee.
2. Write to a unique temporary object owned by that operation. Never overwrite a preferred asset in place.
3. Verify expected media properties, readability, byte count, and digest. A successful encoder exit alone does not establish a valid deliverable.
4. Publish the immutable object with filesystem-appropriate durability and no-clobber semantics. Handle concurrent publication of the same content explicitly.
5. In a short database transaction, revalidate the lease and relevant catalog revisions, install the location and preferred relationship, and enqueue required durable follow-up work.
6. Mark the source disposition and release temporary reservations only after catalog publication is recoverable. Source cleanup is a separate idempotent operation.

There may be an orphaned published object if the database commit fails. That is preferable to a committed playable reference whose bytes were never published. Recovery determines whether to attach the object to the pending operation or reclaim it after its protection window.

Visibility is a deliberate state transition. A Track is playable only after its preferred asset is published and accessible. Search and API availability must converge through the normal publication path without waiting for an unrelated scheduled promotion task. Partially ready Releases may expose only ready memberships with an explicit processing status; they must not claim that all Tracks are playable.

## 7. Moves, upgrades, and deletion

A cross-volume move follows **copy, verify, switch reference, then reclaim**. It is not assumed to be an atomic rename. Readers keep a stable asset revision while the location changes. The operation can resume after failure at any checkpoint.

An accepted preferred-audio upgrade creates or reuses another immutable asset and changes the preferred selection revision. It does not create a new Track or reset favorites, ratings, play history, or playlist membership. Manual preferred-asset locks prevent automated replacement until an authorized editor changes the lock.

Reclamation requires all of the following to be false: a live catalog reference, a pending operation hold, a review or recovery hold, an active stream pin, and an applicable retention requirement. Release deletion removes membership, not shared Track bytes by implication. A final reachability check alone has a check-to-unlink race if another operation can acquire a reference or pin immediately afterward.

Use an atomic asset-lifecycle transition, or an equivalent shared exclusion protocol, that coordinates reclamation with every new reference, hold, and stream-pin acquisition. The proposed lifecycle is `available → reclaiming → reclaimed`. In the same protected transaction that verifies eligibility, reclamation changes the immutable asset revision to `reclaiming` and records its generation and owned locations. New references and pins must atomically verify `available` under that same coordination. Whichever operation wins determines the result: a newly acquired reference prevents reclamation; a successful reclamation claim prevents new use of that revision.

Physical deletion follows the durable transition without holding a database transaction open across network I/O. Each delete acts only on the claimed immutable location generation. A location being reclaimed must not be reused for new publication while an old deletion worker could still act. A new import of the same bytes waits for verified cleanup or publishes a distinct location generation; byte equality does not permit reviving a path subject to a pending unlink.

If deletion fails, the revision remains unavailable for new references and reclamation retries the same owned generation. A crash after unlink but before acknowledgment is reconciled by verifying that exact location before marking it reclaimed. Restoring availability requires an explicit verified recovery transition with all former deletion owners confirmed stopped or fenced at the actual storage-mutation boundary; a database fence alone does not stop a pending unlink, and simply clearing a flag is unsafe. Existing pins must be honored until their use ends. Lease expiry alone is not proof that a stalled reader or cleanup process has terminated, so pin recovery and process isolation must be qualified together.

A grace period is useful but is not sufficient protection by itself. A long stream or delayed retry may outlive it. Versioned asset references and active-use handling are part of the contract. Administrative purge operations must state their affected identities and files before execution.

## 8. Canonical audio policy

The accepted default profile for accepted non-MP3 input is **MP3 using libmp3lame, 320 kbps CBR, 48 kHz**. Existing MP3 input is preserved without unnecessary re-encoding, including MP3 below 320 kbps. Increasing a bitrate label or sample rate is not evidence of improved source quality.

The previous `384k` and `-vbr 4` command is historical evidence, not the new profile. FFmpeg documents `b` for libmp3lame bitrate control and `q` for its VBR quality control; the new profile uses explicit bitrate selection without VBR or ABR mode. [FFmpeg libmp3lame documentation](https://ffmpeg.org/ffmpeg-codecs.html#libmp3lame).

An illustrative conversion argument set is:

```text
-i INPUT -map 0:a:0 -c:a libmp3lame -b:a 320k -ar 48000 -f mp3 -n TEMP_OUTPUT
```

This is a profile sketch, not a final shell command or complete ingestion implementation. Invoke the encoder with an argument array; never interpolate untrusted filenames into a shell. Validate channel handling, stream selection, gapless metadata, tags, embedded artwork extraction, malformed input limits, and the exact packaged FFmpeg build before release. Inputs with unsupported or ambiguous audio streams require an explicit disposition.

Duplicate resolution occurs before unnecessary conversion. Hashing, probing, or fingerprinting may still need I/O and decoding. Existing collection files are not re-encoded merely to make the entire collection uniform.

## 9. Direct playback and compatibility transcodes

Native Melodee clients receive the preferred MP3 at its stored quality. Playback transport supports the agreed seeking and range behavior, validators, cancellation, backpressure, and explicit unavailable-media errors. No background operation may silently lower the preferred quality.

Compatibility requests can require a supported lower bitrate or output profile. These produce temporary derivatives keyed by asset revision and complete profile. They never replace the preferred asset. OpenSubsonic defines `maxBitRate` as a requested limit and `format=raw` as disabling transcoding; its stream endpoint must not itself increase play counts. Implement only the advertised combinations and test their behavior. [OpenSubsonic stream contract](https://opensubsonic.github.io/docs/endpoints/stream/).

A playback session and its subsequent range requests must bind to the same immutable asset revision. Re-resolving the preferred asset independently for each range can splice two different encodings into one playback. Responses and resume behavior must make revision changes detectable. A bounded pin or equivalent verified mechanism protects the old revision while in use.

Prefetching is client-controlled within a budget. It may cache an upcoming Release or a moving window of playlist entries. Fetching bytes, opening a stream, or prefetching does not count as a play. Actual playback reports use the central scrobbling contract. Native temporary playback caching does not introduce permanent offline downloads as a feature.

## 10. Artwork delivery for large grids

The common case is a consumer requesting 100 or more covers in a short burst. The warm path must resolve a precomputed derivative and serve bytes without resizing, provider calls, directory scans, or repeated entity joins for every cover.

Catalog list responses should include the selected image reference and available derivative URLs so the client does not need a separate metadata request per item. The image contract must support a small versioned size set; 64, 128, 256, 512, and 1024 pixels are candidates, not a finalized public contract.

Immutable, versioned URLs and validators allow reuse across views. Updating selected artwork changes its revision and URL. A missing derivative is generated once per key with bounded concurrency; simultaneous requests share the same generation outcome. Invalid images and decompression limits must be handled before they enter repeated generation loops.

Clients should request sizes appropriate to their view and cancel obsolete requests. HTTP connection reuse and reverse-proxy configuration are part of qualification. No numerical cover-grid latency in this baseline is a measured result or promised SLA.

## 11. Cache ownership and bounds

Use bounded in-process metadata caches where justified and filesystem caches for binary derivatives. The operating system's file cache is part of performance measurement. A separate Redis deployment is not required by the architecture.

Each application cache needs a byte or entry limit, expiry or generation rule, eviction policy, observable hit and miss behavior, and a clear owner. Cache keys include relevant source and transformation versions. A new encoder or image recipe cannot silently reuse incompatible derivatives under an old key.

Authorization remains outside shared byte caching. Private response caching must not leak user preferences, playlist visibility, or account data across users or instances. Authentication responses and credentials are never cacheable media. Signed media grants, if adopted, require a documented lifetime and revocation model; they are not assumed by this baseline.

Disk-cache eviction must preserve active readers and pending publications. Cache pressure should reduce speculative prefetch and derivative work before impairing required playback. An unwritable cache cannot justify storing its bytes in PostgreSQL.

## 12. Failure and recovery requirements

| Failure | Required response | Forbidden consequence |
| --- | --- | --- |
| NAS disappears | Mark affected volume unavailable; pause affected work; preserve references | Delete Tracks or write into the missing mountpoint |
| Disk fills during conversion | Fail or retry with owned temporary output; retain source custody | Publish a truncated asset or remove the source |
| Crash after file publication | Reconcile operation and orphaned object | Create a second Track because the first attempt is uncertain |
| Crash after catalog commit | Resume idempotent cleanup | Re-run identity creation or remove the only playable asset |
| Preferred asset changes during a stream | Continue pinned revision; new sessions use new revision | Mix bytes from different revisions |
| Derivative generation fails | Report bounded failure; retry according to policy | Block unrelated catalog reads or create an endless retry storm |
| Concurrent move and cleanup | Revalidate reference and lease ownership | Delete the new target or active source prematurely |
| Wrong image returned by provider | Reject or allow editorial replacement with provenance | Overwrite a manually locked image silently |

## 13. Qualification and outstanding implementation choices

Qualify local storage and at least one supported network-mounted deployment with interrupted writes, missing mounts, low capacity, concurrent reads, process crashes, and cross-volume moves. Test 100, 250, and 500 cover bursts with warm and cold caches during active playback and ingestion. Report p50, p95, p99, bytes, CPU, memory, filesystem waits, and errors; document hardware, network, dataset, and cache state.

Before locking the implementation, settle the object-layout format, digest and verification policy, verified-root/mount anchoring, durable-publication primitives for supported filesystems, atomic reclamation/reference/pin coordination, immutable location generations, stream-pin expiry/recovery, image size and format set, private-cache policy, and derivative capacity defaults. Include adversarial tests that remove or replace a mount after its marker check and acquire a new reference or pin at every reclamation boundary. These choices must satisfy the accepted constraints; they cannot weaken them.

See [Acceptance](../ACCEPTANCE.md) for cross-system scenarios, [Ingestion](04-ingestion-and-metadata.md) for source custody and duplicate decisions, and [Operations](05-jobs-and-operations.md) for backup, job budgets, and restore.
