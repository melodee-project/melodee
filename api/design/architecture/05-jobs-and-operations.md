# Background jobs, notifications, and platform operations

**Baseline:** 0.2.0 · 2026-11-29 · America/Chicago  
**Status:** Accepted operational scope and controls; implementation mechanisms and numeric defaults are proposed until qualified. **Telegram is Core. Webhooks are backlog.**


Quality and reporting integration (0.2.0): Register MQS reassessment, statistical consolidation/snapshot/recompute and large-report export as bounded work types with independently configurable concurrency, using shared resource limits. Capture durable outcomes and meaningful timings from each subsystem; keep high-frequency request/progress metrics out of permanent DB rows. Finalize aggregates and verify coverage before eligible operational detail expires. Back up authoritative reporting facts and non-rebuildable retained summaries; qualify recovery and reporting contention. See [MQS](09-mqs.md) and [reporting](10-statistics-and-reporting.md). Telegram remains Core; Webhooks remain backlog.

## 1. Operating model

`melodee-jobs` is an embedded Rust capability used by `melodee-api`. PostgreSQL stores durable job metadata, schedules, bounded outcome summaries, and the minimum business-event state required for reliable follow-up. No separate Redis, RabbitMQ, Kafka, or workflow service is required for the first production deployment.

The same application can process jobs and serve the API, with explicit resource budgets protecting playback. Internal boundaries should permit a later dedicated worker deployment without changing job identity or catalog semantics. Separate worker services are not an initial installation requirement.

Immediate work is event-triggered. Scheduled work handles reconciliation, cleanup, provider maintenance, backup coordination, and other periodic tasks. Scheduling must not reintroduce an artificial delay between a successfully resolved inbound item and playable publication.

## 2. Durable job contract

A job has a stable identity, versioned type, bounded structured arguments, deduplication scope, desired run time, priority, state, attempts, retry policy, ownership lease, and compact result summary. Job arguments contain semantic identifiers and references, never media bytes, credentials, arbitrary binary payloads, or unrestricted serialized application state.

Suggested lifecycle states are `queued`, `leased`, `running`, `retry_wait`, `succeeded`, `failed`, and `cancelled`. Waiting for an editorial decision belongs to the associated operation rather than pretending a worker is continuously running. Exact field names are implementation details; the lifecycle distinctions are required.

The delivery model is at least once. Handlers establish idempotent effects and use durable checkpoints. A successful claim is not a guarantee that only one process will ever execute the work. A lease generation or equivalent fencing value must prevent an expired owner from committing protected state.

Claiming should use short transactions; file work, encoding, and external calls must not hold open queue transactions. PostgreSQL documents `SKIP LOCKED` as useful for queue-like consumers while warning that it gives an inconsistent general query view. It is a candidate claim primitive, not a complete scheduler or concurrency policy. [PostgreSQL SELECT locking clauses](https://www.postgresql.org/docs/current/sql-select.html#SQL-FOR-UPDATE-SHARE).

Poison inputs must end in a visible failed or review state after bounded attempts. Retrying an unchanged corrupt file indefinitely is not resilience.

## 3. Administrator controls for every job type

Every registered job type must expose administrative controls through the API, Admin UI, and CLI. No job type may hide an unbounded internal worker pool outside these controls.

| Control | Required semantics |
| --- | --- |
| Enabled or paused | Stop new claims for the type; preserve queued work and state |
| Maximum concurrency | Limit the number of active jobs of this type across the supported deployment scope |
| Priority | Influence scheduling among eligible work without permanently starving maintenance |
| Schedule | Configure interval or calendar schedule when the type is schedulable |
| Timeout | Bound the logical attempt and trigger safe cancellation or recovery policy |
| Retry and backoff | Set bounded attempts, delay, and applicable transient-error policy |
| Batch size | Bound per-job work where batching applies |
| Retention | Bound completed summaries and diagnostic detail according to type |

Concurrency of zero means no new claims. Decreasing a limit below the number already running allows current work to drain safely; it does not kill an encoder or interrupt a publication transaction midway. Increasing a limit permits additional claims subject to all other budgets. The UI must show configured limit, active count, queued count, and effective limiting resource so “why is only one job running?” has a useful answer.

Pause, disable, and schedule removal must have distinct documented effects. Removing a schedule prevents future scheduled instances; it must not silently delete already queued work. An explicit cancel operation applies to named queued or active work and records its outcome.

Runtime changes are durable, validated, permission-checked, and audited. Applicable changes take effect without restart. Fields that genuinely require restart must say so before save. Exported runtime configuration contains no secret values.

## 4. Global and resource limits

Per-type concurrency is necessary but insufficient. The scheduler also applies:

- A global active-job budget and bounded claim batch size.
- CPU-heavy limits for encoding, fingerprinting, and image processing.
- A database connection budget that leaves capacity for API and playback authorization.
- I/O limits per physical volume and a shared limit where several mounts share one bottleneck.
- Network concurrency and request-rate budgets per provider or destination.
- AI request concurrency and cost budgets when AI is enabled.
- Reserved capacity and admission policy for current playback and required media requests.

The implementation must acquire budgets in a consistent order or use a reservation model that avoids deadlock and resource hoarding. A job waiting for a provider token should not unnecessarily retain every scarce CPU or database permit. Queue reason metrics distinguish configured pause from resource pressure and delayed retry.

Per-process semaphores cannot establish a deployment-wide cap by themselves. Before more than one worker-owning process is supported, the implementation must atomically coordinate the job claim with durable reservations for its applicable global and per-type limits. A database-serialized reservation mechanism or a fenced single scheduling authority is a candidate; the choice remains a validation gate. Admission must read the effective settings revision at its serialization boundary, not use a stale cached limit. Resource budgets must state their scope explicitly: process, host, volume, provider credential, or full deployment.

Limit reductions apply to claims admitted after the settings change commits. Previously admitted work retains its reservation while draining; a lower limit does not create additional capacity by resetting counters. Pausing at zero likewise prevents subsequent claims while preserving the status of work already admitted. Restart and failover reconstruct active or suspect reservations from durable ownership state before admitting replacements; starting a process must not reset the effective running count to zero.

Fencing prevents stale catalog commits but does not stop an encoder, provider request, or stalled filesystem operation from consuming resources. A lease that expires while the old execution may still be alive is therefore not automatically a reusable physical-resource permit. The supported worker model must terminate or isolate the old execution and confirm release, or retain a suspect reservation and pause the affected capacity until recovery establishes safety. Its accounting must distinguish active, draining, and suspect work so the displayed count does not conceal overlapping executions.

Interactive playback and required artwork should receive precedence over speculative prefetch, full-catalog enrichment, and maintenance. This is an admission and resource-management requirement, not a promise that priority can overcome a saturated or failed disk. Qualification must measure interference under load.

Worker counts must not simply expand to all available CPUs without regard to NAS capacity, database limits, or concurrent listeners. Provide conservative defaults and make them easy to change. Numeric defaults are chosen from measured reference deployments, not asserted in this design.

## 5. Schedules, retries, and cancellation

Schedules store their intended timezone and execution policy. The system must define missed-run behavior, overlapping-run policy, daylight-saving behavior, and leader ownership before enabling calendar schedules. Maintenance should usually coalesce missed intervals rather than enqueue thousands of overdue identical jobs.

Retry classification distinguishes transient unavailability, rate limiting, permanent invalid input, authentication failures, and conflicts requiring refreshed evidence. Backoff is bounded and jittered. Operator-triggered retry is visible as a new attempt on the same durable work, unless the operator explicitly creates a changed operation.

Heartbeat expiry makes work eligible for recovery, not permission for a stale process to publish. Fencing and revision checks apply at all protected commit points. Resuming work uses valid checkpoints; a changed source or changed catalog plan invalidates stale checkpoints.

Cancellation occurs at safe boundaries. The operation reports whether cancellation was requested, acknowledged, already completed, or deferred while a critical publication step finishes. Terminating a subprocess and discarding owned temporary output is different from cancelling a database transaction. Timed-out network filesystem I/O may need additional process and mount isolation; an async timer cannot be treated as proof that the OS operation ended.

## 6. Events and progress

Separate transient progress from durable business effects:

| Event class | Examples | Delivery and retention |
| --- | --- | --- |
| Transient progress | Current stage, percent estimate, bytes processed | Coalesced SSE or equivalent; reconnect obtains current snapshot |
| Durable business effect | Catalog publication requires follow-up; notification delivery is pending | Transactional outbox or equivalent atomic enqueue with the business transaction |
| Administrative audit | Configuration change, merge, permission change, cancellation | Compact structured audit with actor, target, reason, and retention policy |
| General diagnostics | Timing, debug traces, provider bodies, stack context | Structured process/file logs under configured retention; not database logging |

Do not persist every progress tick, HTTP request, or internal event forever. This is not an event-sourced catalog. Outbox rows and delivery records need consumer acknowledgments, deduplication, retry, and cleanup.

SSE clients must tolerate gaps. After reconnection, they fetch the authoritative operation snapshot instead of assuming an unbounded replay history. Progress estimates should reflect known work; unknown totals use stage and counts rather than misleading percentages.

## 7. Notifications in Core

**Core channels are in-app notifications, SMTP email, and Telegram.** Webhooks, Discord, and mobile push are backlog capabilities. Telegram Core means configuration, delivery, failure handling, and acceptance coverage are included in the production baseline; it does not mean every event sends a message.

Administrators configure channel credentials through protected secret handling, destinations, subscriptions, severity thresholds, aggregation windows, and test delivery. Users can opt into supported personal notifications. Administrative filesystem paths, private user activity, and diagnostic details must not be sent to a listener destination by default.

Useful notification categories include persistent inbound failures, a meaningful review backlog, unavailable or low-capacity storage, backup failure, recovery, authentication security events, and selected completion summaries. Avoid one message per imported Track. Aggregate a collection outcome and deduplicate recurring failures while preserving a recovery notification.

Telegram delivery uses the Bot API with a configured bot and verified destination. Message text must be safely escaped for the selected rendering mode. Respect destination-specific and global rate budgets, retry transient failures, and honor returned backoff information. Telegram documents messaging limits and `429` responses; the adapter must not bake an assumption of unlimited throughput into job concurrency. [Telegram Bots FAQ](https://core.telegram.org/bots/faq#how-can-i-message-all-of-my-bot-39s-subscribers-at-once).

Store delivery status and compact sanitized error information. A send whose outcome is uncertain may produce a duplicate if the provider offers no idempotent send contract; the UI must not promise exactly-once external notification delivery. Internal notification identity and retry deduplication still prevent avoidable repeats.

Bot tokens, SMTP credentials, sign-in links, and secrets must not appear in job payloads, exported settings, ordinary logs, or diagnostic bundles. A test message is an explicit administrator action in the product. This document does not authorize sending any current message.

## 8. Installation and deployment

The primary installation is container-first with documented Compose orchestration. The deployment includes PostgreSQL, `melodee-api`, separately built static Admin and Auth UIs, and an HTTPS reverse proxy. Optional providers, AI, monitoring collectors, and external mail delivery are configured independently.

The API remains headless. The reverse proxy can expose `/api`, `/admin`, and `/auth` on one origin without embedding either UI into the API binary. Public sharing needs its own explicitly assigned browser surface; see [API and clients](07-api-and-clients.md).

Volume mounts are explicit and validated against application-visible paths. Run with the minimum filesystem and database privileges required. The default distribution should not need a privileged container. Container images must include or declare the exact required media tooling and startup checks.

AMD64 and ARM64 are target platforms, subject to qualification of native dependencies, encoders, and reference-data adapters. Publish supported combinations instead of implying that an untested architecture is supported. Native Linux installation guidance can follow the same process and configuration contracts without creating a second product architecture.

An installation must remain usable without Google, a remote AI service, a remote metadata provider, or Telegram being configured. Locally supported authentication and administrative recovery are covered in [Authentication](06-auth-and-security.md).

## 9. Configuration and secrets

Separate bootstrap configuration from runtime settings:

| Category | Examples | Authority |
| --- | --- | --- |
| Bootstrap | Bind addresses, database connection reference, initial paths, external origin | Versioned file/environment configuration with documented precedence |
| Secrets | Database password, provider keys, SMTP credentials, bot token, signing/encryption keys if used | Mounted or managed secret references; never returned as plaintext settings |
| Runtime | Job limits, provider order, notification subscriptions, schedules, retention | Validated API-managed configuration persisted as semantic metadata |
| User preference | Genre exclusions, default playback choices, personal notification opt-in | User-scoped API data with permission checks |

The implementation must publish a single precedence rule for defaults, files, environment, and runtime values. Do not allow two competing writable sources to create an unexplained effective value. The Admin UI shows value origin, effective value, validation errors, and restart requirements.

Configuration schemas are versioned and checked at startup. Unknown keys and invalid combinations should fail clearly or produce an explicit deprecation warning according to the setting contract. Bootstrap should not generate a default shared administrator password. Offline local maintenance provides recovery under local administrator control.

## 10. Logging, metrics, and health

Logs support readable terminal output and structured JSON. Include stable reason codes, operation and request correlation, elapsed time, and useful next action. Avoid logging every successful per-Track step at a level that makes a large import unusable. Detailed debug output has bounded retention and explicit activation.

Application logs are written to stdout/stderr and optionally bounded rotating files. PostgreSQL stores only selected audit and operation summaries with a defined product purpose. No general log sink writes into the catalog database.

Metrics should include queue age and depth by type, active jobs, resource waits, attempts and failures, stage durations, discovery-to-playable latency, duplicate dispositions, provider rate limits, volume health and free capacity, stream startup/errors, cover-cache hit rates, image-generation work, database pool saturation, and database/table growth. Metric labels must not contain every Track ID, file path, or request ID.

Expose Prometheus-compatible metrics with access controls appropriate to deployment. The Admin UI provides useful health without requiring a separate monitoring stack. A collector or dashboard is optional for installation.

Liveness means the process can continue operating. Readiness reflects required dependencies such as its database and initialization state. An optional provider outage or one missing media volume produces degraded status and targeted diagnostics rather than repeatedly restarting the whole service. Actual probes must be inexpensive and bounded.

Provide remote diagnostics through the general CLI and local diagnostics/recovery through an API-distribution maintenance utility. Diagnostic exports redact secrets, private user data, host paths where unnecessary, and external credentials. The user should be able to explain an incident without sharing the entire database.

## 11. Backup scope and consistency

A recoverable Melodee backup includes:

- PostgreSQL catalog, canonical IDs, user state, playlists, settings, and necessary audit/operation state.
- Authoritative audio and selected/uploaded images across all volumes.
- Protected authentication credential, opaque passkey/library-state, and cryptographic key object revisions, restored together with their exact database references and security metadata. These are authoritative filesystem objects, never ordinary media-cache contents; preserve their stricter access controls and fail closed if a committed revision is missing.
- Required keys, protected configuration, and a documented path to restore provider credentials.
- Unresolved or pending inputs that are the only surviving copy, or an explicit documented policy accepting their loss.
- A manifest identifying application/schema versions, volume identities, asset inventory, backup timestamps, and consistency boundary.

Derived caches may be omitted when authoritative inputs and transformation definitions are sufficient to rebuild them. An external reference snapshot can be omitted if its exact needed version is reliably reacquirable; otherwise include it or document the loss of deterministic lookup reproduction.

A database dump and unrelated filesystem copies taken at arbitrary times do not automatically form a consistent backup. Implement a validated snapshot or quiesce/inventory protocol covering catalog commits, file publication, moves, and reclamation. Retention must keep assets required by the backup boundary until the backup completes.

Do not put files into PostgreSQL to simplify backup. Backups remain coordinated database and file operations. The administrator controls schedule, destination, retention, concurrency, and verification appropriate to the storage system. The first production backup design can integrate an external backup tool through documented procedures rather than inventing a universal backup engine.

## 12. Restore, upgrades, and rollback

Restore must preserve canonical public identities, favorites, playlists, user ownership, and historical play attribution. The runbook verifies volume markers, asset availability, database/schema compatibility, authentication keys, and media readability before opening the service to clients. Derivative rebuilding runs under background budgets.

Define what happens to active sessions and outstanding tokens after restore. Restoring an older database can resurrect previously revoked state; the recovery design must provide a deliberate session invalidation or key/epoch policy. Authentication details belong to the security design, not an implicit assumption that restoring rows is sufficient.

Upgrades are operator-controlled, versioned, and accompanied by release notes and compatibility requirements. Preflight checks verify database version, schema, disk capacity, backup availability, and required tooling. Do not run undocumented destructive schema transformations merely because a new container starts.

Each migration needs a tested forward path and an explicit recovery path. Downgrading the binary is not guaranteed to undo a schema migration. If rollback requires restoring a pre-upgrade backup, the runbook must account for writes accepted after that backup. Use a maintenance boundary or a validated replay/export plan; do not promise lossless rollback without one.

Keep API compatibility capabilities and client minimum versions visible. Independently deployed clients and UIs must receive a clear incompatible-version response when necessary. Publish supported upgrade ranges and require intermediate upgrades when needed.

## 13. Database efficiency and retention

The reported database-size discrepancy motivates explicit measurement. Measure table data, indexes, outbox and job history, audit data, bloat, and auxiliary data separately at the same workload. Comparing a PostgreSQL instance footprint with a different database's single-file size is not a sufficient efficiency conclusion by itself.

Start from normalized relationships. Each derived column, search index, cached aggregate, or denormalized read model needs a measured reason, refresh rule, and lifecycle. Avoid repeating whole metadata documents per Track or retaining every provider observation permanently.

Set retention separately for successful job summaries, failures under investigation, durable events awaiting delivery, notification records, and security/admin audit. Cleanup itself is a controlled job. It must not remove unresolved reconciliation mappings, live idempotency state, or evidence still required for a reversible merge merely because a generic TTL expired.

## 14. Development and release verification

Routine development must have a short, deterministic feedback loop. The default unit-test command runs in-process tests without PostgreSQL, network services, media conversion, full-catalog fixtures, or load generators. Cold compilation time and test execution time are reported separately.

| Layer | Purpose | Execution policy |
| --- | --- | --- |
| Fast unit tests | Pure domain rules, parser behavior, bounded algorithms, serializers | Default local development cycle |
| Integration tests | Real transactions, uniqueness and races, storage recovery, media-tool contracts | Targeted local work and CI gate |
| End-to-end contract tests | Auth, API/client behavior, import-to-playable scenarios, compatibility clients | Relevant changes and release qualification |
| Scale, soak, and failure tests | 600k-class catalog, large inbound batches, NAS interruptions, memory and storage growth | Separate explicit/nightly or release jobs |

Earlier figures such as 30 seconds for unit execution, two minutes for integration, and five minutes for end-to-end checks are candidate budgets, not measured commitments. Establish budgets on a named reference environment and enforce regressions after measurement. A 45-minute load suite must never quietly become the default unit-test command.

Tests must protect actual failure risks. Real concurrent transactions, interrupted publication, cross-user cache isolation, and repeat imports justify integration coverage. Repeating implementation details in hundreds of trivial assertions does not substitute for those cases. Once relevant verification passes, avoid additional unrelated test passes that delay the normal edit cycle.

Release qualification also covers dependency and license review, an SBOM or equivalent inventory, supported platform builds, clean installation, upgrade, backup/restore, and observability. Dependency pinning improves reproducibility but does not promise that upstream licensing or APIs will never change.

## 15. Operational acceptance scenarios

| Scenario | Pass condition |
| --- | --- |
| Admin changes inbound concurrency from four to one | Running work drains safely; new claims respect one; UI explains the temporary count |
| Admin sets an arbitrary job type to zero | No new claims for that type; unrelated work continues |
| Two workers claim around a crash | Expired ownership cannot commit; recovery produces no duplicate effects |
| Two processes race for the last global or type permit | Only one claim is admitted; limits are not multiplied by process count |
| Settings decrease while another process is claiming | Serialization orders the change and claim; later claims use the new revision and existing work drains |
| Worker restarts while old execution may still be alive | Durable or suspect reservations remain accounted for; no unverified capacity reset |
| Thousands of input failures share one cause | Bounded retries and a useful aggregated alert; no message storm |
| Telegram is unavailable | In-app status shows delayed delivery; API and playback remain operational |
| User reconnects to job progress | Current snapshot restores accurate state without needing every missed tick |
| A NAS is absent during startup | Service reports degradation, never writes into the wrong mount, healthy media remains usable |
| Restore follows an upgrade failure | Documented recovery preserves required IDs and state; incompatible versions do not start silently |
| A large import runs during cover bursts and playback | Measured budgets hold; background work yields within policy |
| Job/event cleanup runs | Bounded history shrinks; pending obligations and required reconciliation evidence remain |

The open implementation items are scheduling ownership scope, atomic deployment-wide permit acquisition, effective settings-revision enforcement, physical execution isolation and suspect-permit recovery, exact retention/default budgets, backup consistency mechanism, restore-session policy, supported platform/tool versions, and performance targets. Multi-process worker support is blocked until integration tests demonstrate the claim, reduction, restart, partition, and stale-worker cases against the selected mechanism. Until then, the supported deployment must enforce one worker-owning process rather than imply unqualified horizontal scaling. Resolve these items through [Validation](../VALIDATION.md) at the gates in [Implementation](../IMPLEMENTATION.md), then encode the results in [Acceptance](../ACCEPTANCE.md) and user-facing runbooks.
