# CLI architecture decision records

These child records refine, not replace, upstream [ADRs 0001–0011](../../../api/design/adr/README.md). Upstream foundational constraints (CMA, headless/no binary database, storage/ingestion, auth, MQL, operations, MQS, reporting) are inherited. Local technical choices are proposed/accepted for this starter and subject to validation, not retroactive user approval.

Record creation, routing, numbering and the status vocabulary are governed by the root [distribution ADR rules](../../../design/adr/README.md) and the root `AGENTS.md`. Use the next free number in this directory and update this index in the same change that adds or retires a record.

| ADR | Decision |
|---|---|
| [0001](0001-api-only.md) | API-only, canonical identity and server-owned policy |
| [0002](0002-contract-first.md) | Pin upstream contracts; no imagined endpoints |
| [0003](0003-security-and-portability.md) | Credential separation, safe local inspection, preview/apply |
| [0004](0004-native-cli.md) | Single native Rust crate, bounded blocking HTTP and fast suites |
| [0005](0005-legacy-schema-verification.md) | Legacy schema-1 verification from observed evidence; fail closed, read-only |
| [0006](0006-openapi-client.md) | Handwritten typed C3 client over the pinned OpenAPI artifact; drift-checked |
| [0007](0007-device-auth-and-credential-store.md) | C4 device grant and Linux `systemd-creds` storage; no plaintext/refresh/approval invention |
| [0008](0008-generated-operation-catalog.md) | Generated 1.0.1 operation catalog; reviewed CLI policy and explicit `admin api` fallback |
