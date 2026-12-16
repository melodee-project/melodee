# OpenAPI contract comparison

From **1.11.1** (`v1.11.1`) to **1.12.0**.

## Result

**No functional wire-contract changes.** Paths, operations, request/response schemas, authentication, authorization, pagination, error contracts and streaming behaviour are identical after release metadata is excluded.

| Item | Previous | New |
|---|---|---|
| Contract version | 1.11.1 | 1.12.0 |
| Artifact SHA-256 | `6cd47dad1f1615a1a29d0cc4e51066d26faca0806635b672ee815c08903b5afa` | `76cf84802120d6f33c807523c82bdf8dee860212b070397725aa5943ab821f37` |
| Artifact bytes | 838,427 | 838,425 |
| Paths | 241 | 241 |
| Operations | 295 | 295 |
| Administrative operations | 132 | 132 |
| Functional SHA-256 | `171bf865ab04bd9d0d54f8bcf828a6715e7b3cd9cacf0157084b42899f209038` | `171bf865ab04bd9d0d54f8bcf828a6715e7b3cd9cacf0157084b42899f209038` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- none

Machine-readable evidence: [`openapi-diff-1.11.1-to-1.12.0.json`](openapi-diff-1.11.1-to-1.12.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
