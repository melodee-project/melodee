# OpenAPI contract comparison

From **1.11.0** (`v1.11.0`) to **1.11.1**.

## Result

**No functional wire-contract changes.** Paths, operations, request/response schemas, authentication, authorization, pagination, error contracts and streaming behaviour are identical after release metadata is excluded.

| Item | Previous | New |
|---|---|---|
| Contract version | 1.11.0 | 1.11.1 |
| Artifact SHA-256 | `5663a58a95b1010947c6a9bd164c2d4843ed68abf953b76beaee6d7ad0b11bfd` | `6cd47dad1f1615a1a29d0cc4e51066d26faca0806635b672ee815c08903b5afa` |
| Artifact bytes | 838,330 | 838,427 |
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

Machine-readable evidence: [`openapi-diff-1.11.0-to-1.11.1.json`](openapi-diff-1.11.0-to-1.11.1.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
