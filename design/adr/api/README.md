# Architecture decision records

These records preserve rationale for the major accepted decisions. They summarize the governing choices rather than duplicating the detailed specifications. Records 0001–0006 establish the accepted direction of baseline 0.1.0 dated November 28, 2026; records 0007–0008 extend it in 0.2.0 dated November 29, 2026; records 0009–0011 record post-baseline authentication, release-versioning and session-refresh decisions; records 0012–0013 are as-built reconstructions that pin implemented ingestion and MQL behaviour against drift. Their implementation mechanics are subject to the named validation gates.

Record creation, routing, numbering and the status vocabulary are governed by the root [architecture decision records rules](../README.md) and the root `AGENTS.md`. Child and component records refine upstream records; they never silently supersede them. A record originally filed as a second "ADR 0008" for session refresh was renumbered to 0011; pre-renumbering evidence that cites "ADR 0008" for session refresh means ADR 0011.

| Record | Subject | Decision register |
|---|---|---|
| [0001](0001-canonical-catalog.md) | Canonical identity, credits, and shared Release membership | D02–D09 |
| [0002](0002-headless-services-and-storage-boundary.md) | Headless applications, normalized metadata, absolute binary-data boundary | D10–D15, D30 |
| [0003](0003-storage-and-ingestion.md) | Physical Storage Volumes and recoverable duplicate-aware ingestion | D16–D20 |
| [0004](0004-native-authentication.md) | Native authentication with a separate auth UI | D14, D24 |
| [0005](0005-query-and-user-state.md) | MQL, canonical listener state, and permanent portability | D21–D24 |
| [0006](0006-operations-and-delivery.md) | Durable jobs, Telegram, operational readiness, fast development | D01, D25–D29 |
| [0007](0007-quality-assessment.md) | MQS, independent validation, evidence, quality and preferred media | D31–D34 |
| [0008](0008-reporting-by-design.md) | Reportable facts, statistics, metrics and retention | D35–D37 |
| [0009](0009-browser-session-boundary.md) | Browser cookie sessions and native bearer sessions | D14, D24 |
| [0010](0010-ecosystem-versioning.md) | API Semantic Versioning baseline 1.0.0 and application Calendar Versioning | D38 |
| [0011](0011-session-refresh.md) | Session refresh windows, rotation and replay detection for long-lived playback | Refines D14, D24 |
| [0012](0012-ingestion-pipeline-as-built.md) | As-built ingestion pipeline: stages, fencing, source bounds, auto-ingest | As-built; refines ADR 0003/0007 |
| [0013](0013-mql-engine-as-built.md) | As-built MQL engine: grammar, bounds, registry, account injection, cursors | As-built; refines D21/D22 |
| [0014](0014-dynamic-playlist-definitions-and-authority.md) | Dynamic definition policy, lifecycle and personal/catalog management authority | Proposed, 2026-12-05; refines D21/D22 |
| [0015](0015-bounded-dynamic-playlist-evaluations.md) | Bounded persistent evaluations, stable shuffle, paging and shared consumers | Proposed, 2026-12-05; refines ADR 0005 |
| [0016](0016-community-rating-membership.md) | Consent-based community rating membership and revocation | Proposed, 2026-12-05; refines ADR 0005/0008 |
| [0017](0017-dynamic-playlist-interchange.md) | Definition JSON, guarded legacy import and evaluated static snapshots | Proposed, 2026-12-05; refines D22 and ADR 0010 |
