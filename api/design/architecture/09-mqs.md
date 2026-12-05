# Melodee Quality Score (MQS)

**Baseline:** 0.2.0 · 2026-11-29 · America/Chicago  
**Status:** Accepted product capability and governing rules; the reference scoring profile and technical limits below are proposed for calibration under V22–V24, not measured quality guarantees.  
**Requirements:** MQS-01–MQS-14; CAT-04, CAT-09–CAT-11, ING-02–ING-07, AUD-01, AUD-05, STO-01, ENG-01.

## 1. Purpose

MQS expresses how well a canonical Track is documented and how suitable its preferred Media Asset is. It is visible in Melodee Admin, reportable via the API and CLI, queryable in MQL, and useful during reconciliation. It is not a measure of musical merit or listener popularity. A favorite, rating, play count, genre preference, Release count, or Artist popularity never changes intrinsic quality.

The design accepts the user's original compact bit-based evidence idea, but separates fact representation from numerical ordering. A bitmask identifies facts; a versioned deterministic policy assigns scores to those facts. A high-order evidence bit must not override a corrupt file, an identity conflict, or an administrator lock.

Four independently inspectable assessments are required:

| Assessment | Question | Authority |
|---|---|---|
| Mandatory validation | Is this proposed input and its accepted Catalog context eligible to publish? | Deterministic validation, accepted resolved fields |
| Metadata Quality Score (MQS-M) | How complete, trustworthy, and consistent are the selected metadata facts? | Field-specific evidence and locks |
| Audio Quality Score (AQS) | How suitable is a specific Media Asset or candidate source for the canonical Track? | Verified audio facts and known source lineage |
| Track identity confidence | Is this input the same canonical Track, a distinct Track, or unresolved? | CMA evidence and reviewed decisions; not the MQS arithmetic |

A convenient overall MQS in the range 0–100 is a reporting and triage indicator. It must not be the sole criterion for choosing audio, creating/merging Track identities, accepting metadata, or removing source files. Expose the components, policy revision, assessment status, concerns, and concise reasons. A high score is not proof of correctness. A low score is not proof of corruption. Identity confidence is separate and may be represented as a typed status rather than a misleading numerical probability.

## 2. Where MQS fits

```mermaid
flowchart TD
    A[Ready inbound input] --> B[Inspect and collect typed evidence]
    B --> C[Resolve Artist credits and Release context]
    C --> D{CMA Track identity decision}
    D -->|Uncertain| R[Hold and review]
    D -->|Distinct| E[Assess new candidate]
    D -->|Equivalent| F[Assess existing and incoming]
    E --> G{Mandatory validation passes?}
    F --> G
    G -->|No| R
    G -->|Yes| H[Resolve fields and choose audio independently]
    H --> I{New audio required?}
    I -->|Yes| J[Normalize if needed and verify output]
    I -->|No| K[Reuse existing asset]
    J --> L[Commit accepted Catalog effects and current assessments]
    K --> L
    L --> M[Playable and searchable]
    L --> N[Compact reporting facts]
```

Cheap file and tag checks happen at inspection; required-field completeness is evaluated after safe local/remote resolution and before final publication. MQS does not require repeated inspection or encoding of an otherwise known duplicate. Exact-byte evidence is considered first where available, but context must still resolve independently. A byte-identical input may contribute valid membership or credit information without adding audio. If an already-known asset is missing or invalid, a matching incoming file may be needed for repair.

Identity resolution may use some of the same raw facts as MQS, but its result is never inferred from a quality score. AIR may propose structured metadata interpretation or an identity candidate; it cannot assign the authoritative numerical result or override a conflict or lock. User-approved, scoped prior decisions are reusable knowledge.

## 3. Required ingestion facts

The rules apply to accepted published content, not every raw observation. Incomplete input may remain in staging, be enriched, or go to review. No dummy year, guessed Artist, invented title, or placeholder Track number is acceptable simply to satisfy a database constraint. An otherwise useful duplicate may inherit already verified facts from the canonical Catalog when the identity/context is established. Incomplete incoming metadata never downgrades a valid canonical entity.

| Fact | Validation contract |
|---|---|
| Source file size | Regular readable file, greater than zero bytes; enforce supported file size and readiness policy. Verify unchanged custody before committing any plan. |
| Audio format and structure | Recognized audio content based on parser/probe, not extension or a few magic bytes alone; at least one supported playable audio stream. Detect malformed/truncated/unsupported input according to the tested inspection policy. |
| Audio duration | Positive, finite, measured duration; guard overflow, invalid time bases and unbounded work. Short interludes and spoken Tracks are valid. |
| Track title | Nonblank display value, including a single Unicode character or emoji, up to 1,000 characters. Preserve punctuation and Unicode exactly except explicitly specified safe boundary treatment. Keep normalized/search values separate. |
| Track number | Integer in 1–5,000, scoped to the intended Release Membership and disc. Zero, negative, parse overflow, unknown and implausible values are invalid; a source value such as `02/12` resolves to position 2 and optional total 12. |
| Release title | Nonblank display value, one character permitted, up to 1,000 characters. |
| Release published year | Known, nonzero, plausible published year, not composition year, file timestamp, or ingestion year. Preserve selected original year for a canonical Release, and treat source-edition year as separate evidence. |
| Main Release Artist | Exactly one resolved Artist. Reserved Various Artists only for confirmed multi-Artist attribution; not for missing facts. |
| Track Artist Credit | At least one appropriately resolved Artist Credit for accepted content. For single-Artist content, a verified inheritance from Release ownership may be appropriate; never blindly inherit Various Artists as a Track Artist. |

Title limits are product requirements. V22 defines Unicode length units and control-character/whitespace treatment consistently in Rust, PostgreSQL, API, CLI and UIs; the recommended starting unit is Unicode scalar values after separating source/display normalization rules. Do not truncate silently, strip quotes, fold distinct displayed text to ASCII, or normalize away emoji. Preserve raw observations outside of indefinite logging only when necessary for review and within size bounds.

A plausible year rule should reject 0, 3934 and impossible values. A proposed initial automatic-admission window is 1877 through the current UTC year plus one, with evidence-based review of outside-window claims (e.g., an unusual historical media publication). A future year in the permitted window is not itself evidence that a Release was published. The final supported range, treatment of partial dates, and exception policy require V22 validation; a date with unknown month/day is valid when a year is established. Do not manufacture January 1 or a zero year. Keep year precision distinct from a full date.

The Track number is not a property of canonical Track identity. For multi-disc Releases, preserve disc number where available, ordered membership and observed position independently. A membership position must be deterministic, positive, and valid within its selected context. Two appearances of the same Track in one Release can be legitimate. Where the source is one long file plus CUE boundaries, the importer must verify supported segment handling before assigning multiple playable Track identities; do not represent the full file as each segment. Initial CUE support may be constrained to metadata for separate files until that validation passes.

### 3.1 File validation cost and safety

A header check alone is not proof of complete decodability. Use bounded probes, trusted file handles, safe parser limits and validation of decoder/encoder exits. For a newly normalized asset, check decoded output properties and duration against the accepted source; detect truncated/empty output and mismatches before publication. For existing MP3 direct preservation, choose a tested integrity validation strategy that detects corruption at the supported confidence level without accidentally decoding the entire Catalog repeatedly. Cache valid inspection results keyed to verified content identity and inspection policy, not mutable pathname or modification time alone. Define the validated inspection level explicitly; a partial probe must not masquerade as full decode verification. Suspicious input can be escalated to full decode in a bounded worker. Never publish corrupt, non-audio, or unsupported bytes as playable merely because tags are complete.

### 3.2 Evidence extraction

| Source | Appropriate evidence | Limitations |
|---|---|---|
| File name | Candidate title, number, Artist, Release, year | Delimiters and punctuation are ambiguous; do not remove legitimate title text automatically |
| Parent directories | Candidate Release/Artist/year context | Directory name is not identity or authority; protect path traversal |
| Embedded tags (ID3, Vorbis, MP4 etc.) | Display text, credits, dates, ordering, technical metadata, provider IDs, embedded art | Source tags can be incomplete, inconsistent, mislabeled or stale |
| NFO | Textual Release/Track claims | Bounded parse; no command execution; validate charset and source association |
| CUE | Disc/Track numbers, titles, credits, segment timing | Validate paths and boundaries; no paths outside the admitted input |
| M3U/M3U8 | Ordered members and optional display/duration hints | External URLs not fetched as inbound files by default; text not proof of identity |
| SFV | Filename inventory and expected CRC integrity | CRC is weak integrity evidence, not a source of trustworthy Artist/title/year except separately parsing the listed filename |
| Melodee Catalog | Resolved identities, canonical fields, aliases, accepted mappings/decisions | Trust validated applicable decisions; not a fresh independent corroboration of its own earlier imported claims |
| Local MusicBrainz via decentdb | Typed external IDs, credits, Release dates/context | Verify data freshness, entity type and identity correspondence |
| MusicBrainz API, iTunes, Spotify and other approved providers | Additional field and identity evidence | Provider policy, caching/rights, rate limits and conflicts; optional enrichment is not universally blocking |
| Administrator/editor | Explicit accepted field, negative match, lock or preferred selection | Authorized, audited and scoped; not exempt from technical file validity |
| AIR | Interpretation of existing observations, constrained suggestions | Not independent proof of audio identity or a verified field source |

Try cheap local evidence first. Parsing can suggest candidate values without turning them into accepted metadata. When required fields remain unresolved, acquire targeted evidence with bounded requests, then review if insufficient. The Melodee Catalog Provider is first-class and supplies verified facts without a network round trip. Field-specific precedence, explicit locks and review are more important than provider count.

## 4. Compact flags, evidence, and confidence

A flag registry is version-controlled and append-only within its compatibility contract. Each independent fact uses a distinct bit position. A PostgreSQL signed BIGINT with nonnegative values can hold up to 63 usable bits per mask; do not use the sign bit or serialize unsafe JavaScript numeric masks. Use textual hex/decimal or named arrays at API boundaries; bit operations use checked unsigned internal values. Scalar integers are not binary objects. No BYTEA, opaque binary fingerprints, base64 encoded blobs, or serialized credential objects in PostgreSQL.

Initial proposed validation registry (stable assignments after V22):

| Bit | Hex | Meaning |
|---:|---|---|
| 0 | 0x001 | File nonempty/readable under validated custody |
| 1 | 0x002 | Audio format and structure meet inspection policy |
| 2 | 0x004 | Positive finite duration established |
| 3 | 0x008 | Track title valid |
| 4 | 0x010 | Release Membership Track number valid |
| 5 | 0x020 | Release title valid |
| 6 | 0x040 | Release published year valid |
| 7 | 0x080 | Main Release Artist resolved |
| 8 | 0x100 | Track Artist Credit resolved |

The required mask in this draft is 0x1FF (511). A mask has no value ordering for quality. For the input/context being validated, `eligible = (present & required) == required && blocking_concerns == 0 && identity_and_publication_checks_pass`. Full mask without those additional checks is not a publish authorization. A passing required mask must be recalculated if accepted context or input revision changes. Record missing versus contradictory versus not evaluated through typed status and reason codes rather than guessing from unset bits.

Use independent masks for evidence sources (file name, directory, tags, NFO, CUE, M3U, SFV, Catalog, local MusicBrainz, external provider families, editorial, AIR suggestion), audio facts (decoding validation level, source format class, output profile compliance, measured clipping/peak evidence, continuity, source provenance availability), and concerns (invalid/truncated, unresolved identity, contradictory field, possible lossy transcode, incomplete measurement, unsupported channel layout, policy lock, stale assessment). Provider presence only sets a source fact when it supplied useful verified evidence; calling an API is not a quality achievement. Source identity and field-level authority must remain available separately: a mask is not a provenance graph. Distinguish observed source and selected evidence. A global source mask alone cannot tell which field was verified.

Reserve unknown bits; older consumers must not mistake a new flag for a previous meaning. Store mask registry version with assessment/policy; validate overflow, sign and unsupported values. A revision that changes definitions requires explicit migration or recomputation. Preserve flags as compact integers and retain concise decision reason codes, not repeated provider documents. Use a small registry plus structured evidence for fields that actually need provenance; avoid one permanent row per trivial boolean per Track.

## 5. Metadata Quality Score

MQS-M evaluates selected canonical metadata, with context for the Release Membership where relevant. It is not a source-file popularity contest. A Track may have several legitimate positions, dates and artworks through membership, so score components explicitly identify scope. For per-Track reporting choose a stable preferred/primary Release context or exclude context-only fields from the Track rollup. Do not let extra Virtual Release memberships inflate the Track's score. A context-specific assessment is allowed for an inbound plan and is not copied as a second canonical Track.

### 5.1 Proposed reference scoring profile (calibration only)

Weights are deliberately explicit to make a reproducible test fixture possible. Adopt final weights through V23; they are not approval to enable automatic upgrades using uncalibrated values.

| Field group | Maximum points | Scope |
|---|---:|---|
| Track title | 20 | Track |
| Accepted Track Artist Credits | 20 | Track |
| Release title | 10 | Release/context |
| Main Release Artist | 10 | Release/context |
| Release year | 10 | Release/context |
| Track number/order | 10 | Membership/context |
| Useful typed external identity evidence | 8 | Track/Artist/Release as appropriate, no repeated count |
| Valid selected artwork | 5 | Track or appropriate fallback context |
| Canonical Genre assignments | 3 | Track; optional |
| Other useful descriptive metadata | 4 | Track; capped, e.g. aliases, lyrics/notes when legitimate |

Example scoring rule: `round_half_up(sum(weight * authority_factor_basis_points) / 10000)` with integer arithmetic, clamped 0–100. Each group contributes at most its weight. Example candidate authority factors: unresolved/missing = 0; valid but single weak observation = 0.50; applicable consistent source metadata = 0.75; corroborated independent evidence or validated Catalog decision = 1.00; explicit locked authoritative value = 1.00. Conflicting evidence is flagged and escalated where meaningful. A validated Catalog decision receives the highest automated authority; manual locks take precedence even if numeric points tie. No group gains points simply for additional provider responses, repetition of the same claim, long text, artwork copies, or multiple IDs for the same fact. Evidence independence must be explicit (an online provider and its local mirror are not independent corroboration).

This example assigns 80 points maximum to required context groups and 20 to optional enrichment. Missing optional data cannot block ingestion or audio upgrades. V23 may tune weights or exclude context fields from canonical reporting after benchmarking. Scores for different policy versions or scopes are not directly comparable. If a context is unavailable, report the status, coverage and scope rather than silently choosing a favorable denominator. The API exposes the components and reasons; never imply that 96 points equals 96% probability of correctness.

### 5.2 Field selection policy

1. Preserve explicit authorized locks and manual corrections, scoped to the field/entity/membership.
2. Reuse validated CMA decisions and independently corroborated Catalog facts when applicable.
3. Evaluate provider and embedded metadata against resolved identities; prefer specific typed evidence over ambiguous text, with field-specific authority.
4. Fill genuinely missing unlocked fields with reliable evidence; do not replace correct stronger values with weaker assertions.
5. Record conflicts and actionable reasons. Do not manufacture a compromise title or silently choose a new year merely to improve completeness.
6. Metadata updates may occur even when incoming audio is rejected as redundant. Audio replacement may occur even when the incoming metadata has a lower score. Never clear a good field because a candidate lacks it.

Metadata reconciliation is not a mechanism for overriding a canonical Release's selected original year/title with a new commercial edition. It may add previously unknown context and evidence under the Catalog policy.

## 6. Audio Quality Score and preferred-asset selection

AQS evaluates a specific source or selected Media Asset, not the number of Release memberships. Preserve enough trusted provenance to distinguish the original source characteristics from the resulting stored MP3. A 320 kbps MP3 derived from a low-quality MP3 does not become high-fidelity audio by changing nominal bitrate. A genuine lossless source normalized once under the preferred profile may be desirable, but lossless labeling alone does not prove the master is better or even that its lineage is lossless.

The accepted default remains **non-MP3 to MP3 320 kbps CBR, 48 kHz using libmp3lame; existing MP3 preserved without re-encoding**. MQS does not retroactively convert the Catalog, force a source change, or authorize an alternative permanent format. Preserve known input properties and output properties separately. An inferior existing MP3 may be playable and accepted when no better equivalent is available; do not upconvert it to game the score. On-demand compatibility derivatives are not candidates for preferred Media Asset status.

### 6.1 Eligibility and evaluation dimensions

| Dimension | Rule |
|---|---|
| Integrity and completeness | Hard eligibility gate for selection; invalid source/output does not win by other points. Duration disagreement may be identity evidence, not a reason to trim input. |
| Source format and lineage | Known lossless-to-preferred conversion, verified existing MP3, known lossy source, unknown lineage are separate facts. Treat unknown as unknown; do not infer an exact earlier bitrate from spectral analysis. |
| Source encoding suitability | Codec/profile, original bitrate, CBR/VBR, sample rate, channels and bit depth when meaningful; compare like with like. No blanket preference for more channels, kHz or bits. |
| Output profile | Expected stored format, actual checked technical properties, seek/decoding behavior. Preserve existing MP3 per policy, even if not 320/48. |
| Audible concerns | Measured clipping, severe damage or clearly inferior source evidence; optional/expensive measures bounded by need. Peak or loudness alone does not indicate fidelity. |
| Preference and context | Manual selection/lock, distinct master concerns, compatibility, confidence and switching threshold. |

MP3 is lossy and bit depth is not normally a meaningful encoded property. Report bit depth when defined by the source/format and leave it unknown/not applicable otherwise. Do not populate a required arbitrary integer for unavailable bit depth. ReplayGain and peak are technical metadata; compute or import when useful without changing stored audio. A different remix, edit, live Track, cover, or classical interpretation can be a distinct Track even when nominal duration and encoding match.

### 6.2 Proposed reference scoring profile (calibration only)

A possible 100-point profile assigns 35 to verified source lineage and suitability, 25 to validated encoded quality/profile, 25 to integrity/completeness evidence, and 15 to supported measured concerns and applicable audio characteristics. Integrity is also a hard gate; an invalid asset has no eligible score. Each subscore has a versioned lookup rubric with an explicit unknown state. Report confidence/measurement coverage so unknowns are not presented as defects or as verified perfection. The final per-codec categories, treatment of unknown lineage, clipping evidence, thresholds and expected improvement margin must be chosen from representative tests in V23. Use fixed-point/integer deterministic arithmetic, explicit rounding, bounds, and stable sorting. If evidence does not establish a clear improvement, retain the existing asset. Do not invoke AI to estimate fidelity from filenames or tags.

The proposed combined display MQS is `round_half_up((MQS-M + AQS) / 2)` if both are valid, current and compatible in scope/policy. Otherwise show pending/stale/partial status and individual available components, not a made-up zero or average. Equal weighting is a reporting prototype only. It cannot authorize replacement; V23 validates final weights and grade labels. Identity confidence and required-field mask are never weighted into this number.

### 6.3 Comparing equivalent candidates

- An exact byte match can reuse an already verified available asset. Resolve contextual Catalog changes independently.
- For nonidentical bytes, establish equivalence using CMA. If distinct, evaluate as new content. If unresolved, retain source and present review; do not compare MQS to decide identity.
- Compare incoming source's expected suitable output and actual provenance against the current preferred asset, using the same approved policy. Existing candidate facts may be refreshed without re-encoding. Treat missing/unavailable current asset as a repair case, not a normal lower-quality replacement.
- Verify permission, manual locks, source identity and current asset revision. Only a supported, sufficiently evidenced improvement proceeds to normalization if required. Prefer incumbent on ties or insufficient margin to prevent needless churn; deterministic candidate ordering for a fresh Track uses stable evidence and content keys. Multi-worker decisions re-evaluate under current locked/transactional state.
- Verify final output properties and integrity after conversion; assess output before reference switch. If it fails or is no longer preferable, keep current preferred asset, retain/quarantine source as appropriate, and record the reason. Do not overwrite old bytes in place. A switch never changes canonical Track ID or user state.
- Reconcile metadata and membership changes even if the audio selection is unchanged; use the best independently justified fields. Persist concise provenance and reasons for consequential decisions.
- Reclamation is a distinct safe storage operation; a higher AQS or MQS never grants deletion authority. Verify referenced playable asset, retained sole-copy work, current source generation and cleanup policy. Old active streams remain protected.

Example, with illustrative scores only:

| Candidate | MQS-M | AQS | Decision |
|---|---:|---:|---|
| Current Track with well established metadata, satisfactory MP3 | 98 | 76 | Preserve canonical ID, metadata and listener state |
| Equivalent incoming lossless source with incomplete raw tags | 64 | 96 | Inherit verified required fields; if final output is truly preferred under validated policy, upgrade audio |
| Result | 98 | 96 | MQS 97 under example profile; not evidence that improvement happened until committed |

An incoming 320 kbps MP3 with known lossy-to-lossy lineage does not automatically outrank an incumbent with better evidence. A 24-bit source with a worse master does not win solely because it is larger. A slightly different master whose identity or preference is disputed is reviewed. Low quality existing content should remain playable if accepted; report it for future improvements rather than making the user's collection disappear after a policy revision.

## 7. Conceptual persistence and C# field inventory

Keep current assessments and concise significant history. Current scores are derived facts of specific input revisions and policy. Normalize authoritative relationships; derived summaries are allowed only with documented refresh/invalidation and measurement. No duplicated whole metadata files or large provider payloads. The following is not final DDL.

| Relation or boundary | Representative fields |
|---|---|
| `tracks` | Internal ID, stable public ID, title/display/sort/normalized variants, created/updated, current revision |
| `release_memberships` | Release/Track IDs, position, disc, source ordering and part titles when context-specific |
| `media_assets` | Asset ID, volume/reference, content digest (text), size, MIME/codec, actual output facts, immutable revision |
| source audio facts | Asset/source reference, source format/bitrate/sample rate/bit depth/channels/VBR, verified provenance and assessment level; retain compact selected provenance, not source bytes |
| current Track assessment | Track ID, context selection/scope, current metadata score, current overall score if comparable, status, validation/source/concern masks, policy and registry version, assessed input revisions, timestamp |
| current audio assessment | Asset ID/revision, source and actual output reference, AQS, validity and concern flags, policy version, timestamp |
| selected field provenance | Entity/field/context, selected evidence source and typed identifier, trust decision, lock/revision; store only useful evidence |
| significant decision | Operation ID, Track/source/asset references as appropriate, previous/new score and policy, disposition, reason code, actor and time; avoid indefinite full snapshots |

Choose whether current assessments use columns, compact one-to-one relations, or a validated projection; avoid duplicating the same score across all three. Uniqueness and revision checks prevent stale assessments overwriting current results. Metadata edits invalidate metadata-dependent scores; preferred media switches invalidate overall score; relevant evidence/policy changes mark dependent assessments stale. Read APIs expose status and revision. Incremental reassessment is bounded by job limits and may recompute from retained facts; expensive new analysis is explicit and separately scheduled. No automatic playback invalidation merely because a score is stale.

### 7.1 Legacy C# Track field mapping

This inventory preserves all listed information or a discoverable derivation, not the historical denormalized table or historical ID semantics. Deferred fields remain in migration/reporting contracts as applicable; absence of optional metadata does not block publication. Exact bounds and units are set by reviewed DDL/API contracts.

| Legacy property/properties | New ownership and availability |
|---|---|
| Id, ApiKey | Canonical Track internal/public identifiers; namespaced legacy mapping, not reused blindly |
| AlbumId | Release Membership relationship; no mandatory single Release FK on Track |
| Title, TitleSort, TitleNormalized | Track display, sort and normalized lookup values; preserve Unicode/quotes; title limit 1,000 |
| Genres | Fixed canonical Genre association, multiple per Track |
| Moods | Optional normalized descriptive associations, deferred presentation if needed |
| Comment, Notes, Description | Typed optional textual metadata with limits, locks and appropriate visibility |
| ReplayGain, ReplayPeak | Selected Media Asset analysis; units documented, null when unknown |
| ImageCount | Derived from actual applicable image associations; count semantics specify explicit vs fallback |
| SongNumber, SortOrder | Release Membership ordinal/position/disc, explicit order; legacy names only at import boundary |
| FileName, FileSize, FileHash | Source name as bounded provenance if useful; storage reference and verified asset byte size/digest; legacy hash domain named |
| Lyrics | Optional text with provenance and rights controls; functionality may be backlog, do not place embedded file payloads in DB |
| PartTitles | Track-level text or ordered part titles when intrinsically applicable; membership context when different |
| Duration | Verified audio duration in explicit integral units (recommend milliseconds), display conversion at API |
| SamplingRate, BitRate, BitDepth, ChannelCount, IsVbr | Media Asset and compact source facts; documented units, unknown/not-applicable distinctions |
| BPM | Optional analysis, with source/confidence and nullable value; no expensive computation on normal request path |
| ContentType | Verified asset MIME/media type, not extension-derived authority |
| IsLocked | Explicit scoped metadata/identity/preferred-asset locks; import translates meaning and reports unsupported scope |
| CreatedAt, LastUpdatedAt, LastMetaDataUpdatedAt | Entity lifecycle, metadata revision/assessment timestamps; distinguish original legacy dates and new ingestion times |
| Tags, AlternateNames | Bounded normalized tag/alias associations, original display values where required |
| LastPlayedAt, PlayedCount, CalculatedRating | Authorized canonical listener data and derived aggregates; not intrinsic Track quality; distinguish history coverage |
| ItunesId, AmgId, DiscogsId, WikiDataId, MusicBrainzId, LastFmId, SpotifyId, DeezerId | Typed external identifier associations, namespace by provider/entity/identifier kind; verify conflicts and avoid new provider columns |

Legacy display names and identifier labels may appear in an import mapping or external adapter only. Native UI, MQL, code, and API use Artist, Release, Track, Media Asset, and Release Membership.

## 8. Operational contract and reporting

Every assessment returns a status, policy version, scope/revisions, validated facts, missing fields, concerns and a concise reason. Every consequential inbound decision records independent Catalog and Media actions and the evaluated comparisons. Retain enough information to explain which evidence won, what was held, and which expensive work was avoided. Use stable machine-readable reasons such as `required_field_missing`, `identity_unresolved`, `exact_bytes_reused`, `equivalent_preferred_retained`, `preferred_upgrade_verified`, `quality_tie_retained`, `locked_field_retained`, `source_lineage_unknown`, `output_validation_failed`, and `assessment_stale`. Exact wire enum names will be pinned before release.

Example log (illustrative, no real content or measured latency):

```text
INFO ingestion.reconcile operation=example-42 track=example-track
  identity=equivalent media_action=retain catalog_action=add_membership
  metadata_policy=mqs-prototype-1 audio_policy=mqs-prototype-1
  validation_mask=511 required_mask=511
  reason=quality_tie_retained conversion_avoided=true duration_ms=34
```

Do not write every intermediate inspection log into PostgreSQL. Use current assessments, compact business facts, bounded diagnostic detail, and aggregate histories described in [Statistics and reporting](10-statistics-and-reporting.md). Quality distributions distinguish policy versions, current/stale/missing counts and comparison scopes. A new scoring policy alone is not a physical quality improvement.

Melodee Admin's Track detail includes assessment breakdown, source provenance summary, review and locks, preferred Media Asset and quality concerns. The Quality Explorer provides filtered/paged reporting, before/after comparison preview, reassessment and export. An editor may propose a correction; destructive actions require the appropriate stronger permissions and explicit storage policy. CLI/API support inspection, read-only MQL selectors and authorized reassessment jobs. Examples (proposed syntax and routes):

```text
melodee-cli tracks quality <track-id>
melodee-cli query tracks 'audioQualityScore:<60'
melodee-cli query tracks 'qualityConcern:conflictingMetadata'
melodee-cli catalog quality-report --output csv
melodee-cli catalog reassess-quality --dry-run
```

Expose typed MQL fields for overall/metadata/audio score, assessment status, policy version, concerns and verified asset technical characteristics. Unknown comparisons follow MQL null semantics; no implicit missing=0. Querying quality must not trigger a recalculation, file read or remote provider request per row. Score filter permissions and export limits are enforced server-side.

## 9. Validation and initial implementation packet

Before the S1 vertical slice, implement pure typed validators, registry tests, a structured assessment result, and representative fixture vectors. Select deterministic integer rounding and policy revision representation. V22 validates required-field rules and input inspection. V23 establishes the scoring rubric and preferred-asset policy before automatic upgrades. V24 validates persistence, reassessment and reportable metadata fields. Never claim a model or benchmark has proved a threshold without evidence.

Initial fixtures should include: zero-byte file; mislabeled non-audio; truncated MP3; legitimate short Track; Track number zero/5,000/5,001; emoji-only title; quote-containing title; 1,000/1,001-character titles; missing year/3934; confirmed Various Artists Release with real Track Credits; same Track in two memberships with different positions; conflicting typed external IDs; duplicate exact bytes with a new Virtual Release membership; different Tracks with identical title and identical quality scores; existing verified metadata plus preferable new source; known inferior source upconverted to 320; failed normalized output; locked current asset; concurrent upgrade retry; assessment under a changed policy; unknown source/score. A synthetic expected-behavior fixture set may seed unit tests but does not replace real media and calibration fixtures.

See [acceptance](../ACCEPTANCE.md), [implementation](../IMPLEMENTATION.md), [validation](../VALIDATION.md), and [ADR 0007](../../../design/adr/api/0007-quality-assessment.md).
