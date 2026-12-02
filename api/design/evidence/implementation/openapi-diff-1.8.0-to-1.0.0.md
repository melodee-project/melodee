# OpenAPI contract comparison

From **1.8.0** (`99148fd3fb5b76ea63e3c65ad60fe618e7037148`) to **1.0.0**.

## Result

**No functional wire-contract changes.** Paths, operations, request/response schemas, authentication, authorization, pagination, error contracts and streaming behaviour are identical after release metadata is excluded.

| Item | Previous | New |
|---|---|---|
| Contract version | 1.8.0 | 1.0.0 |
| Artifact SHA-256 | `95ef6337e5167d46989d2ada9ac82481e40fa85f7dfdd51914991e43d7ae05b0` | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| Artifact bytes | 438,378 | 438,851 |
| Paths | 159 | 159 |
| Operations | 183 | 183 |
| Administrative operations | 76 | 76 |
| Functional SHA-256 | `4d7c9b53656ca39f67faff1666cd2652632d31408b3152524be9c1ddaa9cab9d` | `4d7c9b53656ca39f67faff1666cd2652632d31408b3152524be9c1ddaa9cab9d` |

## Expected release-metadata changes

- `info.description`
- `info.license`
- `info.version`
- `x-melodee-contract-provenance`
- `x-melodee-contract-status`

## Functional changes

- none

Machine-readable evidence: [`openapi-diff-1.8.0-to-1.0.0.json`](openapi-diff-1.8.0-to-1.0.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
