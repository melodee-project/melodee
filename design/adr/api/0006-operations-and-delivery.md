# ADR 0006 — Durable operations and a practical development cycle

**Status:** Accepted direction. **Date:** 2026-11-28. **Decisions:** D01, D25–D29.

## Context

The service must process a large collection without impairing playback. Operators need useful progress, failure reasons, resource controls, notifications and recovery. The previous 45-minute normal testing cycle is unacceptable. The new Rust test environment is replaceable; the C# source remains protected.

## Decision

Use embedded durable PostgreSQL-backed work and schedules, with idempotent effects, bounded retention and administrative controls for every job type. Enforce per-type concurrency together with global and resource limits. A lowered limit drains work safely; zero pauses new claims. Provide in-app, SMTP and **Telegram in Core**; keep **Webhooks in backlog**.

Deliver container-first installation, typed configuration, secret handling, logs/metrics, health, backup, restore and upgrade procedures. Separate fast unit tests from integration, security, media, client-contract, scale and soak suites. Deliver the greenfield architecture in end-to-end slices and preserve historical sources through staged cutover.

## Consequences

Lease expiry does not prove physical work stopped; resource accounting and stale-owner protection must remain sound. Backups include the database and authoritative object revisions, including protected auth objects and pending sole-copy work. Recovery and performance claims require rehearsals and measurements. A successful small demo does not satisfy the committed production feature set.

Detailed contract: [operations](../../../api/design/architecture/05-jobs-and-operations.md), [implementation](../../../api/design/IMPLEMENTATION.md), [acceptance](../../../api/design/ACCEPTANCE.md). Validation: V13, V16–V17, V19–V21. Acceptance: A41–A54.

**0.2.0 amendment:** [ADR 0008](0008-reporting-by-design.md) governs source reporting capture, retention and report workload qualification. Quality reassessment and reporting jobs obey per-type/global/resource controls.
