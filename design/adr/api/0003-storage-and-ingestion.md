# ADR 0003 — Physical storage and recoverable ingestion

**Status:** Accepted direction. **Date:** 2026-11-28. **Decisions:** D16–D20.

## Context

The collection spans local and network storage. Duplicate-heavy arrivals should not waste conversion work or create more Catalog identities. Providers can be unavailable or rate-limited, and separate scheduled promotion/insertion phases delay playable content.

## Decision

Use one Catalog across registered physical Storage Volumes. Validate actual mount identity before writes. Discover ready input, resolve identity, normalize only needed content, and publish through a recoverable workflow. Resolve byte reuse, canonical identity, and Release membership independently. At-least-once work must have idempotent effects.

Normalize non-MP3 audio to 320 kbps CBR MP3 at 48 kHz by default and preserve existing MP3. Keep optional enrichment and AI advisory work bounded and independent of otherwise resolved playable publication. General logs must explain stages, timing and disposition.

## Consequences

Filesystem/database atomicity is not assumed. Mount changes, interrupted publication, stale workers, stream pins, garbage collection, source custody, and cross-volume moves require explicit recovery ownership. Existing historical media is initially read-only; later cleanup is separate from ordinary inbound policy. Provider/AI decisions never bypass identity conflict checks or manual locks.

Detailed contract: [storage](../../../api/design/architecture/03-storage-and-media.md), [ingestion](../../../api/design/architecture/04-ingestion-and-metadata.md), [migration](../../../api/design/architecture/08-migration.md). Validation: V01, V03–V04, V10–V13, V16. Acceptance: A24–A34.

**0.2.0 amendments:** [ADR 0007](0007-quality-assessment.md) adds MQS admission and quality rules; [ADR 0008](0008-reporting-by-design.md) requires source outcome/timing capture.
