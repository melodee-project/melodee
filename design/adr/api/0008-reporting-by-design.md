# ADR 0008 — Statistics and reporting captured at the source

**Status:** Accepted direction. **Date:** 2026-11-29. **Decisions:** D35–D37. **Amends:** ADR 0005 and ADR 0006 (listener statistics, operational data capture and retention).

## Context

The operator values Catalog size and growth, ingestion performance, duplicate prevention, quality, playback, charts, storage utilization and system health. Retrofitting analytics after implementation loses historical data. The earlier Rust database growth makes indiscriminate event retention unacceptable.

## Decision

Define reportable business facts and their grain, identity, time, unit, scope and lifecycle as part of every applicable implementation packet. Persist canonical outcomes and durable effect identities atomically with relevant metadata; count verified storage effects only after their actual completion. Accepted scrobbles remain authoritative listening facts; requests and prefetch do not count as playback. Provide compact historical summaries, versioned metric definitions, and authorized API/CLI/Admin reports, with personal reports available through consumer clients.

Separate durable business facts and useful aggregates from bounded in-memory/external operational metrics and diagnostic logs. Prefer PostgreSQL for structured statistics, filesystem for binary objects, no mandatory collector or analytics service. Aggregate with replay-safe semantics, coverage and freshness. Do not reconstruct business totals by scraping logs or misrepresent resettable counters as lifetime statistics.

## Rejected alternatives

- Add reporting after Catalog import: cannot recover missing historical milestones or qualified playback evidence.
- Retain every cache hit, request and progress tick as a permanent DB row: unnecessary write amplification and growth.
- Sum overlapping dimensions, retries or legacy cumulative and event history: inflates counts.
- Treat model acceptance rate as accuracy or an MQS policy change as physical audio improvement: misleading.

## Consequences

Instrumentation starts in S0/S1, while report presentation matures in later slices. Reports identify canonical grain, units, policy, occurrence windows, missing/unknown coverage, actual vs estimated storage savings and permissions. Retention must preserve necessary history and correction/idempotency evidence. Qualify reports while playback, covers and ingestion compete for resources. No mandatory external telemetry.

Detailed contract: [Statistics and reporting](../../../api/design/architecture/10-statistics-and-reporting.md). Validation: V25–V27. Acceptance: A66–A79.
