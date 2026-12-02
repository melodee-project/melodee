# Melodee glossary

Use these terms in native domain models, API fields, UI labels, CLI commands, logs, and documentation. Capitalization in explanatory prose is optional; semantic consistency is required.

| Term | Meaning | Distinction to preserve |
|---|---|---|
| CMA | Canonical Music Architecture, the identity-centered design of the Melodee Catalog | Sources, media files, Release memberships, and listener state have explicit relationships rather than duplicated identities |
| Artist | A real individual, group, ensemble, or other accepted credited identity; also the reserved Various Artists system identity | A billing string is not automatically an Artist |
| Artist Alias | An evidenced alternative name for an Artist, with appropriate scope | Equal names do not prove two entities are one Artist |
| Artist Credit | A relationship between an Artist and a Track or Release, with a role and ordering/presentation metadata | Featured, composer, conductor, and other roles are not ownership shortcuts |
| Main Release Artist | The single required Artist used for a published Release's principal attribution | Multiple Track credits do not violate this cardinality |
| Various Artists | The reserved system Artist for a Release intentionally representing multiple primary Artists | It is not a fallback for unknown or failed metadata resolution |
| Track | A canonical playable item with stable identity; may be music, speech, an interlude, comedy, or another kind of content | A Track is neither a file nor an occurrence in a Release |
| Track Variant | Descriptive language for a materially distinct live, remix, edit, or alternate Track | This does not require an edition hierarchy or a mandatory new entity/table |
| Release | A listener-facing titled and ordered presentation of Tracks with one main Release Artist | Native Melodee does not use a different noun for this entity in different interfaces |
| Canonical Release | The stable representation of an underlying original Release, potentially assembled from accepted sources | A commercial reissue does not automatically become another Release |
| Real Release | Shorthand for an original/coherent Release, contrasted with a compilation-style Virtual Release | Both kinds use the same shared Track relationships; "real" does not imply owning physical files |
| Virtual Release | A first-class compilation or collection whose ordered memberships reference canonical Tracks, including exclusives | It is not defined by a percentage of Tracks already present in the Catalog |
| Release Membership | An ordered association between a Release and a Track, with appropriate disc/position/display metadata | It does not create another Track identity or another favorite state |
| Playlist | A user-managed ordered sequence of entries referencing Tracks | The same Track may appear more than once intentionally |
| Playlist Entry | One addressable occurrence in a static playlist | Entry identity differs from Track identity |
| Dynamic Playlist | A saved, validated MQL definition evaluated under the requesting user's authorization and context | The definition is distinct from any evaluated snapshot |
| MQL | Melodee Query Language, a typed and bounded server-owned query language | It is not raw SQL or a client-only filter implementation |
| AIR | AI-Assisted Reconciliation, optional structured interpretation and advice | Not identity, quality or deletion authority |
| MQS | Melodee Quality Score, versioned quality assessment and overall reporting indicator | Not a listener rating, a duplicate proof or a deletion permission |
| MQS-M | Metadata Quality Score, assessment of selected verified metadata in a declared scope | Independent of audio quality and provider call count |
| AQS | Audio Quality Score, assessment of a particular candidate or preferred Media Asset | Nominal encoding properties alone do not establish fidelity |
| Validation Mask | Versioned integer flags representing independent verified required facts | Mask magnitude is not quality rank; context and blocking concerns also matter |
| Quality Policy Version | Version of the deterministic quality rubric and comparison rules | Different policy versions are not inherently comparable |
| Reportable Business Fact | Structured committed outcome or accepted listening fact used for reporting and recovery | Not a log line, a retry or a request count |
| Metric Grain | The unit counted once, e.g. canonical Track, membership, input generation, attempt or effect | Grain determines denominator and deduplication |
| Time to Playable (TTP) | Elapsed from first discovery of a source generation to accepted playable availability under declared health | Queue, readiness and review delay are separately observable |
| Time to Searchable (TTS) | Elapsed from first discovery to accepted searchable availability | Not a provider lookup completion time |
| Catalog | The unified logical collection of canonical entities and relationships | It spans physical storage locations |
| Storage Volume | A registered physical storage point as seen by the service, such as a local path or mounted NAS/NFS path | It is not a listener access group or a separate logical Catalog |
| Media Asset | An immutable stored object or revision, such as an audio file or artwork image | Its metadata may be in PostgreSQL; its binary bytes never are |
| Preferred Audio Asset | The selected playable asset revision for a canonical Track | Replacing it does not replace the Track identity |
| Derived Asset | Rebuildable output from authoritative content and a versioned recipe, such as a thumbnail or requested transcode | User-supplied original artwork is not automatically rebuildable |
| Inbound | Sources awaiting discovery and processing | It is not yet published content |
| Working Storage | Temporary custody for work in progress, including verified copies and normalization output | Some pending files may be the only retained source and therefore require recovery protection |
| Observation | Source metadata, evidence, or a reported relationship awaiting interpretation | It is not automatically a canonical entity |
| Reconciliation | Resolving observations and historical state to canonical entities with evidence and conflict rules | It may result in a match, new identity, distinct identity, or review |
| Duplicate | An explicitly specified form of redundancy: bytes, accepted equivalent Track, or duplicate relationship | Say which meaning applies; they are not interchangeable |
| Merge | An audited identity consolidation with reference/state reconciliation | It is more than updating two foreign keys |
| Split | A reviewed correction separating identities previously conflated | Perfect historic attribution may be impossible without retained evidence |
| Favorite / Like | A positive personal state on a canonical entity; these are equivalent product intent in this design | Final API spelling and legacy `starred` aliases are a contract validation item |
| Listening Event / Scrobble | A client-reported playback event used by Melodee for authorized listening history and statistics | Download, prefetch, cover fetch, and stream-start HTTP requests are not proof of listening |
| Job | Durable background work with a type, parameters, state, policy, and execution attempts | It is not synonymous with a spawned thread or process |
| Job Concurrency | Maximum eligible simultaneous executions under per-type, global, and resource controls | It differs from provider request rate and batch size |
| Core | A committed part of the redesigned product or the production cutover scope | A Core feature can be implemented after foundations; it is not an indefinite backlog item |
| Validation Gate | A specific unresolved technical decision with required evidence and a deadline in the implementation sequence | It does not reopen accepted product choices |

## Boundary terms

Historical filenames and external protocol fields retain their exact source spelling when referenced. For example, an OpenSubsonic response can require an external `song` field and a file tag can be named `AlbumArtist`. Those are adapter concerns. Native objects remain Track and main Release Artist respectively.

A provider's identifier for a composition, a commercial release, or a particular performance must be stored with its provider and entity-type namespace. Do not relabel every provider identifier as a Track ID and assume equivalence. Native names remain consistent even when the provider uses a different domain vocabulary.

