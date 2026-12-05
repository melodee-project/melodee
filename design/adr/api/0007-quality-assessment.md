# ADR 0007 — Deterministic quality assessment and independent reconciliation

**Status:** Accepted direction. **Date:** 2026-11-29. **Decisions:** D31–D34. **Amends:** ADR 0001 and ADR 0003 (quality selection and required admission facts).

## Context

The collector needs a reliable way to decide which equivalent inbound Track contributes better audio or metadata. A single opaque ranking, a nominal bitrate, or the number of metadata providers called cannot establish correctness. The legacy Track schema is a useful field inventory but couples several responsibilities. Efficient duplicate prevention and reporting require explicit assessment data before publication.

## Decision

Introduce Melodee Quality Score (MQS), with mandatory validation, metadata quality, audio quality and independent CMA identity confidence. Represent verified facts with versioned independent compact integer flags; compute scores deterministically under an explicit policy. Require valid audio and resolved Track title, membership position, Release title/year, main Release Artist and appropriate Track Artist Credits. Missing mandatory information goes through resolution or review rather than invented placeholders.

First establish Track equivalence with CMA. Select the best justified metadata and preferred audio independently, preserving identity, locks, memberships and listener state. The Melodee Catalog is a first-class metadata provider; validated applicable local facts receive highest automated trust without counting prior unverified claims as independent corroboration. Retain compact source/encoding provenance. No audio or other binary objects in the database.

## Rejected alternatives

- Raw bitmask numerical ordering: high bits accidentally dominate meaningful quality factors.
- Whole-input winner: throws away better metadata or audio from the losing input.
- Score-based duplicate identity or deletion: unsafe even when two candidates score equally high.
- Re-encoding existing MP3 to raise nominal bitrate: does not recover fidelity and contradicts D17.

## Consequences

Assessments require scope, input revisions, provenance, flags, status and policy version; stale or unknown values are not zero. Scores, query fields and significant decisions are visible to authorized editors/operators. Validate the field rules, scoring rubric and automatic-upgrade margin using representative evidence before enabling unattended quality replacement. Policy changes alone must not remove playable Tracks or inflate physical improvement statistics.

Detailed contract: [MQS](../../../api/design/architecture/09-mqs.md). Validation: V22–V24, alongside V01/V04/V12. Acceptance: A55–A65.
