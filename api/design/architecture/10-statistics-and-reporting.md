# Statistics and Reporting

**Baseline:** 0.2.0 · 2026-11-29 · America/Chicago  
**Status:** Accepted foundational capability; metric semantics and collection contracts are design requirements. Exact physical schema, query plans, retention defaults and SLOs are validated under V25–V27.  
**Requirements:** STAT-01–STAT-17; USR-05, AUD-04, ECO-03, OPS-05–OPS-10, ENG-01–ENG-03.

## 1. Design intent

The operator must understand the size, composition, quality, growth and health of the Catalog; what happened to inbound material; and how listeners use Melodee. Statistics are an integral part of each subsystem's business contract, not an add-on that reconstructs missing history from diagnostic logs. Capture the necessary data at the moment an operation establishes its outcome.

The platform exposes reports via the authorized native API, Melodee CLI and independent Admin UI. Personal listening summaries are also available to authorized consumer clients. The API remains headless, and no frontend or CLI connects directly to PostgreSQL. A chart is a presentation of data, not a second authoritative store. Generated chart images are filesystem assets, never binary database objects. No mandatory external telemetry, data warehouse, separate analytics engine, Redis, or message broker. Begin with PostgreSQL and bounded in-process metrics; introduce additional dependencies only when measured needs justify them.

The key distinction is between durable business facts, current relational state, historical aggregates, operational metrics and troubleshooting detail. Preserve sufficient facts for honest reports; never write a permanent row for every HTTP request, cover read, cache hit, provider retry or progress tick.

## 2. Reporting architecture and authority

```mermaid
flowchart TB
    subgraph service[melodee-api]
        CMA[CMA and MQS]
        ING[Inbound and jobs]
        PLAY[Playback and scrobbling]
        STORE[Storage and cache]
        EXT[Metadata and AIR]
        AUTH[Authentication]
        FACTS[Committed business outcomes]
        METRICS[Bounded operational counters and histograms]
        LOGS[Structured diagnostic logs]
        REPORT[Authorized report queries]
        CMA --> FACTS
        ING --> FACTS
        PLAY --> FACTS
        STORE --> FACTS
        EXT --> FACTS
        AUTH --> FACTS
        ING --> METRICS
        PLAY --> METRICS
        STORE --> METRICS
        EXT --> METRICS
        ING --> LOGS
        AUTH --> LOGS
    end
    FACTS --> PG[(PostgreSQL structured facts)]
    PG --> AGG[Bounded aggregate and snapshot jobs]
    AGG --> PG
    PG --> REPORT
    METRICS --> OBS[Metrics endpoint and current health]
    LOGS --> OUT[stdout and optional rotating files]
    REPORT --> ADMIN[Melodee Admin]
    REPORT --> CLI[Melodee CLI]
    REPORT --> CLIENTS[Authorized personal statistics]
```

| Data class | Examples | Authority and lifecycle |
|---|---|---|
| Canonical current state | Artists, Releases, Tracks, memberships, asset references, current assessments | Normalized PostgreSQL; current truth, transactional |
| Durable business facts | Accepted ingestion disposition, committed upgrade, accepted scrobble, consequential administrative change | Compact structured rows/receipts, linked to operation and policy; sufficient for recovery/reconciliation |
| Historical aggregate | Daily ingestion counts, Catalog size snapshot, quality histogram, chart aggregates | Derived and rebuildable within retained evidence; older finalized buckets carry coverage/provenance if raw operational details expire |
| Live operational metrics | Queue depth, cache hits, response latency, CPU/memory, provider throttling | In-process bounded counters/histograms and optional external Prometheus-compatible scrape; reset-aware, no high-cardinality labels |
| Diagnostic detail | Stage traces, errors, provider request context | Structured external logs with redaction and rotation; never business reporting authority |

Do not confuse metrics sampled since service start with durable lifetime totals. If a Prometheus service is absent, current health and business reports still work. Report coverage, freshness, sample boundaries, source class and known limitations. When an aggregate is stale or missing, display that fact instead of inventing zero or pretending it is current.

### 2.1 Instrumentation is a work-packet deliverable

Each implementation work packet identifies: reportable entity/event, source of truth, unit, denominator, dimensions, occurrence time, identity/idempotency key, atomicity boundary, privacy class, retention, and tests. No requirement to instrument every method. A meaningful operation with committed effects must make those effects observable through the relevant report. Early S1 ingestion/playback work includes capture before the first real corpus is processed; dashboards may be delivered later. A feature is not complete if its required historical facts are absent.

## 3. Metric dictionary: Catalog and growth

Use canonical active identities, not counts of source files, obsolete aliases or memberships. Report retired/unresolved entities separately where useful. An explicit metric definition identifies the grain. Initial metric names are proposed, not finalized API fields.

| Metric | Definition / source |
|---|---|
| Active Artists | Count distinct accepted canonical Artist IDs; explicitly identify whether the reserved Various Artists system identity is included (recommend separate count) |
| Releases | Count published active canonical Release IDs; include Real and Virtual, separately reported |
| Canonical Tracks | Count accepted active distinct Track IDs, including accepted live/distinct variants; no weighting by memberships or credits |
| Playable Tracks | Active Tracks whose preferred asset is authorized/available under the stated health assessment; separate unavailable/unknown; avoid probing every file for a dashboard |
| Release Memberships | Number of ordered Release occurrences; intentional repeats count as occurrences, not distinct Tracks |
| Unique preferred Media Assets | Distinct asset IDs referenced as preferred; separate other authoritative and derived objects |
| Total playable duration | Sum verified preferred durations once per canonical Track; report missing/unknown durations and unavailable scope separately |
| Release year distribution | Group active Releases by canonical published year, not ingestion date; count unknown explicitly for historical/unpublished scope |
| Track acquisition distribution | Group by first accepted Catalog publication, separately from imported historical acquisition dates |
| Catalog changes | New/merged/split/retired/repaired Artists, Releases and Tracks; count committed operations and net entity deltas independently |
| Metadata completeness | Required validation status, optional field coverage, missing artwork, unresolved items and locked values by field |
| Artist participation | Distinct Tracks with role-specific credits; totals across Artists can exceed global Track count |
| Audio properties | Distinct preferred assets or Tracks with a declared grain, codec/bitrate/sample rate/channel distributions, source provenance availability |

Use snapshots or compact change summaries for historical growth, starting from the first durable publication. A graph of historical Catalog size is not `count(current Tracks created before date)` when merges and removals have occurred. Daily end-of-period snapshots, optionally with low-frequency intra-day buckets, are an acceptable design. Record capture time, timezone/bucket, current revision or watermark, and whether the snapshot is complete. Do not fabricate snapshots for dates before instrumentation or historical import. An acquisition date from C# is a separate imported fact. Make net growth reconcilable with committed creation/retirement facts where retained; distinguish migration from ordinary inbound growth.

## 4. Ingestion and reconciliation reporting

The grain is an inbound operation and its distinct item/source generation. A retry is an attempt at the same operation, not another successful input. A changed source generation or intentionally submitted new import is distinguishable. Separate attempted work, terminal item outcomes and committed Catalog/Media changes. Detailed stage telemetry may expire after summary consolidation; the operator must still understand historical throughput and duplicate prevention.

### 4.1 Capture points

| Capture point | Fields needed (conceptual) |
|---|---|
| Discover/ready | Operation/item reference, volume scope, observed source generation, first-discovered time, ready time; source bytes if measured |
| Claim/start | Job type, attempt ID, queue and admission time, current config/policy versions; retry reason |
| Inspect | Validation outcome and reason, inspected item count, measured duration/bytes when available, inspection time |
| Resolve | Identity dispositions and candidate evidence categories, source/provider class, bounded stage durations; no raw model/provider dump |
| MQS | Assessed policy/revision, validation status, before/after score components where meaningful, reason |
| Normalize | Required vs skipped, reason, successful/failed conversions, input/output bytes, elapsed duration and actual CPU if measured |
| Commit | Durable logical effect ID, independent Catalog and Media action, canonical references, new entities/memberships, accepted upgrades and metadata effects, actual committed timestamps |
| Visible | First playable and first searchable availability under the defined contract; unavailable/review outcomes separate |
| Finalize | Terminal outcome, retry count, source disposition state, summarized counts, measured elapsed times, retained unresolved reason |

No per-frame/per-byte/per-progress event is necessary. Source paths and detailed raw observations are privileged and bounded; never include secrets in report outputs. For a large batch, aggregate stage measurements by a defined bounded item/chunk/operation grain and retain per-item detail only where needed for actionable review, deduplication or recovery. Do not attach an entire 40,000-item JSON payload to a single summary row.

### 4.2 Ingestion outcome metrics

| Metric | Grain and meaning |
|---|---|
| Inputs discovered, ready, inspected | Distinct input item generations reaching respective milestones, in declared window |
| Completed inputs | Mutually exclusive terminal item outcomes: new preferred audio published, equivalent preferred retained/reused, verified upgrade, explicit rejection, or terminal failure. Review/queued are outstanding states unless a report defines review handoff as terminal for an attempt; label clearly. |
| Exact byte reuse | Count confirmed byte reuse decisions, not filename matches |
| Equivalent Track reuse | Count inputs confirmed equivalent with no new audio needed; may overlap exact byte reuse; report union separately for duplicate rate |
| New canonical Tracks | Count committed Track creation effects, not inbound files |
| Preferred upgrades | Count committed reference switches; do not count proposals, failed conversion or retry |
| Catalog-only improvements | Membership/metadata/credit changes with no new audio; separate from audio outcomes |
| New Artists/Releases | Count committed identity creates, distinct from resolved/reused identities |
| Reissues reconciled / Virtual Releases created | Count committed Release reconciliation effects; separate new virtual vs already-existing membership updates |
| Reused Artist resolutions / compound credits resolved | Verified reuse or structured credit outcomes; label as resolution activity, not a speculative count of nonexistent rows |
| Duplicate Artists prevented | Count actual equivalent identity creation avoided when defined by a resolution action; never equate every lookup hit with a distinct counterfactual Artist row |
| Duplicate candidates/review backlog | Open items by reason and age; separately count new/reviewed/reopened decisions |
| Conversions avoided | Eligible non-MP3 inputs not converted because verified reuse; an already MP3 source did not require conversion anyway |
| Duplicate rate | Distinct completed eligible inputs with confirmed equivalent/exact reuse or upgrade as defined, divided by same-grain completed eligible inputs; publish numerator/denominator and whether upgrade included |
| Failure rate | Failed attempt or terminal input rate, explicitly distinct; never silently mix attempts with distinct inputs |
| Source bytes / normalized bytes | Actual measured bytes by stage and grain; distinguish read/written bytes from persistent asset size |

A single item can add membership, improve artwork, and avoid audio conversion. Do not force all side effects into one count. For the stacked terminal disposition chart, use disjoint outcomes and show outstanding review separately. For cross-cutting improvement metrics, document overlaps. An imported compilation of 15 existing Tracks and 3 new Tracks reports 18 inspected inputs, 15 reuse and 3 new outcomes, 18 valid memberships (if newly committed), and only required new audio. Repeating the same operation after a crash produces no extra committed effects; a deliberate later reimport may count as a new processing attempt with reuse, but does not increase Catalog size or claim repeated reclaimed bytes.

### 4.3 Time to Playable and bottlenecks

Record UTC instants for durable workflow boundaries. Use a monotonic clock for elapsed spans within a process; across restarts compute durable end-to-end elapsed time with clock-skew handling and mark invalid timing. Define discovery-to-ready, ready-to-claim, ready-to-playable, first-discovery-to-playable (TTP), and discovery-to-searchable (TTS). The main TTP definition starts at first discovery of that source generation and ends when the required canonical content is committed and playable via the API under normal health. Report readiness wait, queue wait and review wait separately; never hide manual/provider delay by starting the stopwatch after it. Distinguish new publication from reuse of previously playable content; for a new Virtual Release, measure availability of its new membership context. No TTP value for a permanently rejected/unresolved item; report time to terminal/review and counts excluded from latency statistics.

Break down discovery, inspection, matching, evidence, MQS, conversion, verification, publication, DB commit, and search visibility. Stage elapsed times may overlap, so their sum is not necessarily total wall time. Track p50/p95/p99, counts and time-window definitions; report small-sample limitations. Do not average percentiles from separate periods: use mergeable bounded histogram buckets or recompute from retained samples. Measure throughput as completed distinct items per time window and optionally CPU seconds or bytes per operation. Separate batch size, new-vs-duplicate mix and hardware/reference workload for benchmark comparisons.

## 5. MQS and AIR analytics

| Metric | Contract |
|---|---|
| Metadata, audio, overall MQS distribution | Current comparable Track assessments under declared scope/policy; include stale, missing, partial, invalid counts and total population |
| Average/median score | Computed only for eligible current comparable values; include sample count and policy version; not probability of correctness |
| Quality changes | Before/after comparable policy assessments linked to committed metadata/audio improvements; distinguish changed assessment policy from changed facts |
| Source quality/provenance coverage | Count known source lineage vs unknown; technical profile compliance separate from confidence in fidelity |
| Quality concerns | Counts by concern/reason and scope; a Track may have several concerns |
| AIR requests | Actual attempted calls by provider/model/task, outcome, latency, rate limits, budget and token use where returned; missing cost/token data remains unknown |
| AIR recommendations applied | Count validated accepted decisions and policy-only rejections; separate recommendation generation from committed application |
| AIR corrections / reviewed agreement | Count later human correction/reversal among defined reviewed cohort; report denominator, sampling and observation window; do not claim overall model accuracy from acceptance rate |

Historical score summaries are partitioned or labeled by scoring-policy version and context. Do not connect an old MQS time series to a new algorithm as if physical audio quality changed. Display discontinuity or recompute a comparable cohort from retained facts; mark missing evidence. Preserve prior summaries rather than silently rewriting them. Report quality policy rollout progress. Use [MQS](09-mqs.md) for selected facts, validation and scoring rules.

No AI is needed to calculate reports. AI optional integration failure cannot prevent report execution over current local data. Do not retain raw prompts/responses indefinitely for analytics; record compact outcome and necessary review evidence under privacy and retention rules. No user secrets, listening history or media bodies in external AI reporting payloads by default.

## 6. Playback statistics, Charts and listening history

Authoritative personal listening data originates from accepted native scrobbles or translated supported compatibility reports, never from file reads or prefetch. Use a stable logical client playback/event identity, authorized user, canonical Track and optional actual Release Membership/Release context. A membership alias and its canonical Track must resolve to the same user state. Do not collapse distinct intentional repeat plays. Refer to [API and clients](07-api-and-clients.md) for the protocol contract and V14 for the qualifying-play policy. Establish the event model early; exact qualification thresholds and supported adapter capabilities remain explicit gates.

### 6.1 Capture and dimensions

| Fact | Meaning |
|---|---|
| Event identity and source | Instance/user/client namespace, stable event or playback-session identity, source/protocol, replay protection and provenance |
| Occurrence and receipt | Client occurrence time subject to validation, server receipt, qualification/finalization time; late/offline delivery is not a new occurrence date |
| Target | Canonical Track ID and optional verified context; preserve attribution as needed for later identity correction without multiplying state |
| Playback evidence | Actual reported playback interval/duration, seek/pause/stop/completion when supported; do not infer duration from bytes fetched or nominal Track duration |
| Qualification | Declared policy/version, accepted play count effect, completion/skipped/unknown status, trusted coverage |
| Delivery mode | Direct/transcoded/unknown only when attributable to the event; network fetch mode alone does not establish listening |
| Imported history | Source namespace, stable IDs, event or undated cumulative count, coverage interval and overlap status |

Use compact normalized event rows; no per-second database heartbeat history. Consolidate periodic checkpoints within the authorized session and persist the minimum evidence needed for qualifying/finishing/recovering events. Validate replay, out-of-order delivery, time bounds, duplicate requests and unrealistic durations. Protect against a client creating arbitrary stats for another user. User deletion/correction and export/import must remain well defined. A raw untrusted client event is not automatically a counted play.

| Report | Semantics |
|---|---|
| Track plays / top Tracks | Qualified events counted once per canonical Track; undated imported summaries reported separately or incorporated only with proven non-overlap |
| Listening time | Reported validated listening duration, not Track length multiplied by counts; distinguish unknown/partial coverage |
| Top Artists | Declared credit-attribution policy: primary-only or inclusive accepted performance credits; each Artist-Track play counted at most once per Artist; inclusive Artist totals need not sum to global plays |
| Top Releases | Actual verified playback context; unknown/standalone remains separate, never arbitrarily attribute every play to all containing Releases |
| Distinct Tracks/Artists played | Distinct canonical IDs over window, not sum of daily distinct counts |
| Favorites/ratings/dislikes | Current state or explicitly captured historical change facts; distinguish current totals and changes over time |
| Recently played / discovery | Accepted event occurrence order with stable tie-breaker; first known play, not necessarily first lifetime play when legacy coverage incomplete |
| Hour/day/month/year activity | Explicit timezone, half-open time intervals, daylight-saving behavior, date boundaries, late events |
| Completion/skip/interruption | Defined status based on available client signals; unsupported clients contribute unknown, not fabricated completion |
| Native/compatibility usage | Authorized aggregate by known client/protocol/delivery mode; no device fingerprinting or external telemetry |

All time windows are half-open `[start,end)` with UTC storage; display local timezone explicitly. Default per-user timezone may fall back to configured instance timezone; no assumption that every date has 24 hours. Relative windows have a fixed evaluated `asOf`. Chart ties use deterministic ordering. For history spanning merges, resolve canonical references and invalidate/recompute affected derived reports; do not rewrite source evidence into a false history. Splits require evidence-aware attribution and report unresolved attribution. No guessing which new Track a historical play belonged to.

### 6.2 Historical summaries and late data

The original C# export includes both cumulative counts and individual events. As specified in [Migration](08-migration.md), never sum overlapping representations blindly. Retain source-aware undated or coverage-qualified residual counts, with explicit overlap reconciliation. A count lacking a date cannot be allocated to a monthly chart; a count lacking listening duration cannot produce hours. Report the dated coverage and unknown values. An import rerun must not add counts a second time. Keep later legitimate unlike or rating corrections intact.

A late accepted event updates its occurrence bucket through a durable dirty-bucket marker or equivalent recomputation path; at-least-once worker execution must not double the aggregate. A published chart has an `asOf` and revision; define whether it is recomputable or finalized. If finalized, document corrections/versioned republication. Do not label missing historical coverage as no listening. Personal summaries are authorized; community charts require explicit aggregate policy and no user-level private data leakage. An annual recap is a natural future presentation of the same facts, not a new tracking system.

## 7. Storage, artwork and operational metrics

| Metric | Source and distinction |
|---|---|
| Referenced authoritative audio/image bytes | Sum distinct actual asset IDs/sizes in declared scope, no multiplication by Release memberships; unavailable volume size is last known or unknown |
| Physical volume utilization/free space | Measured filesystem statistics by volume and underlying filesystem where identifiable; shared mounts may overlap, so do not blindly sum capacity |
| Derived cache/staging bytes | Measured by bounded inventory/counters; pending sole-copy work remains protected, not disposable |
| Audio storage avoided | Explicit counterfactual baseline and estimation method (e.g., measured expected normalized size for confirmed reused candidate); never equal raw FLAC bytes by default or mix with actual reclaimed bytes |
| Actual reclaimed bytes | Verified physical unlink/reclaim result, count only once; if hardlinks/shared filesystem allocation mean physical free space differs, label logical file bytes and measured free-space change separately |
| Artwork/cache metrics | Requests, cache hits/misses, generated variants, single-flight coalescing, bytes, warm/cold delivery latencies and eviction; client cache hits generally not observable on server |
| API | Requests by route template, status family, p50/p95/p99, active requests/streams, error and timeouts; no raw URL/user/path labels |
| Jobs | Running/queued/failed, age, stage time, retries, cancellations, permits in use, effective concurrency limit, schedule delays |
| Resource health | RSS, CPU, DB pool wait/usage, disk availability, subprocess counts, volume errors; scope and sample freshness explicit |
| Providers | Latency, outcomes, rate limiting, circuit state, cache outcomes, request budgets by configured provider class |
| Auth/security | Aggregate successful/failed auth and security events as permitted, without tokens, magic links, credentials or unnecessarily identifiable labels |

Operational metrics may use existing safe Rust instrumentation, process/system APIs and Prometheus-compatible export. Counters reset on restart; histograms are bounded, monotonic within process lifetime, and avoid high-cardinality user/Track/path/model-request identifiers. Use route templates, configured provider names and finite reason enums. Protect metrics endpoint and diagnostics with the deployment/role policy. Local statistics should remain useful without a metrics collector; if durable daily counters are desired, periodically persist bounded aggregates with reset-aware semantics and document crash gaps. No database write per cover request. Resource reservations and throttling remain enforced independently of metrics sampling.

## 8. Persistence, aggregation and retention

### 8.1 Logical schema contract (not final DDL)

| Relation or projection | Purpose |
|---|---|
| Canonical relations | Current counts and dimensions; existing `artists`, `releases`, `tracks`, memberships, credits, asset references, assessments |
| Ingestion operation/item outcomes | Compact identities, milestones, terminal outcome, committed effect references and current reason; retain needed retry/custody data |
| Ingestion run/stage summary | Bounded counters and elapsed histogram/count/sum by run or time bucket, policy/config revision, attempt vs effect grain |
| Playback event and imported count facts | User/Track identity, qualifying evidence, timestamps/coverage, optional context, stable source keys; not duplicate of every stream request |
| Catalog snapshots | UTC period/asOf, counts, duration/bytes and scope, coverage and source revision |
| Statistical buckets | Typed metric family/version, window, bounded dimensions, count/sum or approved histogram representation; avoid generic untyped EAV for every field |
| Dirty aggregate markers / processing receipts | Unique source effect/revision and affected bucket, replay-safe recomputation or incremental checkpoint |
| Quality summary | Scope/policy/version, current/unknown/stale counts and histogram; significant improvement effects reference existing decision facts |

Prefer set-based SQL, indexes justified by common queries, compact integer counters, defined duration/byte units, and normalized foreign keys. Store no binary objects (including serialized histograms, image charts, raw waveform payloads or compressed event batches). Use structured scalar columns or a bounded relational representation for numeric histogram buckets; JSON is not an excuse for object storage. No separate reporting database initially. Avoid unnecessary per-entity daily snapshots at 600K scale; choose aggregate grain based on report use. Current authoritative data may be queried directly with indexed pagination or cached snapshots; any cached result identifies freshness and authorization scope.

### 8.2 Exactly-once observable effects, at-least-once execution

1. Commit a canonical change and its compact reportable business outcome or durable outbox reference in the same PostgreSQL transaction. Never report a planned upgrade as committed before the preferred reference switch. Do not report physical deletion as completed until verified.
2. Use a stable logical effect ID tied to operation/source generation and revision. Retry after commit returns existing effect or resumes uncompleted work. Database constraints protect against duplicate effects across workers.
3. Aggregation may run more than once; choose deterministic recomputation/replacement by bucket, or atomic idempotent incremental checkpoint/receipt. Never increment an aggregate independently and then mark a receipt in an unrelated transaction.
4. Handle out-of-order events, late imports, user-state merges and corrections with scoped recomputation. Record freshness watermark, failed bucket and recovery state. A materialized report is not a second source of truth.
5. Finalize bounded summaries before deleting operational detail needed to reconstruct them; verify counts/coverage. Keep enough compact idempotency/custody evidence for the supported replay window. Never purge facts still needed for source safety, pending imports, security, correct counts or manual decisions. Older aggregates may no longer be fully rebuildable once details expire; explicitly document that limitation.

### 8.3 Proposed retention defaults

| Data | Initial default proposal; validate V26 |
|---|---|
| Accepted listening history and historical user state | Long-term by default, subject to user privacy/deletion/export and operator policy |
| Catalog acquisition/growth and consequential reconciliation facts | Long-term compact history; retain correction evidence as required |
| Daily statistical summaries | Long-term; configurable downsampling/archive policy |
| Detailed ingestion execution history | 90 days after terminal verified disposition and safe consolidation |
| Detailed completed job history | 30 days after safe consolidation |
| Provider diagnostic detail | 14 days, bounded and redacted |
| Raw logs | Configurable rotation/size limits, not PostgreSQL |
| High-frequency metrics | In-memory and/or external monitoring retention policy |
| Pending review, sole-copy work, unresolved imported preferences | Retain until resolved or explicitly authorized disposition; not an age-based cache |

Retention values are proposals, not hard-coded user-approved thresholds. Validate physical database footprint, index/TOAST growth, churn and cleanup against real workloads, including 600K Tracks and multiple users. Track stats storage separately from Catalog, jobs, auth and WAL. Expired idempotency receipts may not make supported replays unsafe; define lifetime and rejection/re-resolution semantics. A backup includes authoritative reporting facts and durable summaries that cannot be reconstructed, alongside the consistent Catalog and files. Derived caches can be regenerated.

## 9. API, MQL, CLI and administration

Provide authorized report resources with typed metric names, units, filters, date range, timezone, grouping, scope, stable pagination and bounded query cost. Example response shape (illustrative contract, not OpenAPI):

```json
{
  "metric": "catalog.canonicalTracks",
  "definitionVersion": 1,
  "asOf": "2026-11-29T14:00:00Z",
  "scope": "catalog",
  "unit": "tracks",
  "value": 42000,
  "coverage": "complete",
  "source": "canonical_catalog"
}
```

A report over incomplete history identifies the covered period, source and exclusions. Distinguish null/unknown/not-applicable from zero. Include sample size and denominator for rates; never emit nonfinite numbers. API responses may expose both exact integers and human-readable formatting at the client boundary; large counts/byte fields need a safe cross-language representation. For export use streamed/paged CSV/JSON and bounded jobs for large exports; never build entire collection in memory. CSV cells with user-controlled formulas require documented safe spreadsheet-export handling without silently changing authoritative text. Cancel abandoned requests and expensive work.

Proposed API/CLI capabilities:

```bash
melodee-cli stats catalog --output json
melodee-cli stats catalog --group-by year
melodee-cli stats ingestion --period 7d --breakdown stage
melodee-cli stats reconciliation --period 30d
melodee-cli stats quality --group-by artist
melodee-cli stats playback --period 30d
melodee-cli stats playback --user angie --output csv
melodee-cli stats storage
melodee-cli stats ai --period 30d
```

The user selector requires explicit cross-user privilege; a listener defaults to their own statistics. A publicly visible chart or Dynamic Playlist does not confer authorization to raw personal history. Export/log/dashboards use same permissions as the underlying data. MQL remains read-only, can select canonical entities by quality/technical properties, user state and supported statistics, and supplies filter context where permitted. It is not a general analytics SQL engine. Validate field/type/version/permission and avoid arbitrary client-defined aggregation SQL. Exact endpoint and command spelling remains a design gate.

Melodee Admin includes Statistics & Reports navigation: Catalog Overview/Growth, Catalog Quality (MQS), CMA Reconciliation, Ingestion Analytics, Listening Statistics/Charts (authorization-aware), Storage Utilization, Metadata Provider Health, AIR Usage & Effectiveness and Platform Performance. Reports support date ranges, comparison, sorting, drill-down and CSV/JSON. UI displays metric definitions and freshness, policy versions and unknown states; no fabricated charts or static placeholder metrics masquerading as actual results. Drill-down is bounded and leads to actionable review/operation details. Consumer clients receive personalized chart/statistics surfaces appropriate to their role; no access to Admin solely for personal reporting. Use existing UI stack; no charting library is selected here.

## 10. Performance and security qualification

Treat statistics query cost as a budget: under active streaming, 100+ covers and inbound, reporting must not exhaust DB pools or worker capacity. Use statement timeout, indexed filters, limits, cancellation and reserved playback capacity. Expensive exports/rebuilds are configurable job types with bounded concurrency. Benchmark cold/warm queries, charts, growth series, quality histograms and concurrent CSV export at representative 40K and 600K scales. Measure additional DB bytes, index write amplification, CPU, memory, ingestion TTP, playback/search/cover latency and aggregation lag. Set concrete measured budgets before public release (V27), not by asserting untested performance numbers.

Verify privacy through roles and cross-user access tests, including shared/public charts, MQL aggregation, caching, export and metrics labels. No mandatory analytics callback or external telemetry. Provide user-state deletion/export semantics and protect aggregate disclosures from trivially identifying private individuals in a four-user installation; choose explicit community visibility policy rather than assuming aggregation is anonymous.

The first implementation slices must include instrumentation capture before historical ingestion begins. V25 establishes the metric dictionary, event grains, idempotency and time/coverage semantics. V26 establishes storage/retention/rollup and recovery. V27 qualifies report contracts, privacy and performance. See [acceptance](../ACCEPTANCE.md) and [ADR 0008](../../../design/adr/api/0008-reporting-by-design.md).
