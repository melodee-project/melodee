# Architecture decision records

These records preserve rationale for the major accepted decisions. They summarize the governing choices rather than duplicating the detailed specifications. Records 0001–0006 establish the accepted direction of baseline 0.1.0 dated November 28, 2026; records 0007–0008 extend it in 0.2.0 dated November 29, 2026; records 0009–0010 record post-baseline authentication and release-versioning decisions. Their implementation mechanics are subject to the named validation gates.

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
