# OpenAPI contract comparison

From **1.8.0** (`v1.8.0`) to **1.9.0**.

## Result

**No functional wire-contract changes.** Paths, operations, request/response schemas, authentication, authorization, pagination, error contracts and streaming behaviour are identical after release metadata is excluded.

| Item | Previous | New |
|---|---|---|
| Contract version | 1.8.0 | 1.9.0 |
| Artifact SHA-256 | `37c0a8dcec2cfc7dbd627d0360a29a86a63b3f08b0f269b79618ee9a0932bac7` | `41b7668baab7f339999e9e4589806349c1ab93665ee6399100293373361a4e3c` |
| Artifact bytes | 799,075 | 798,784 |
| Paths | 234 | 234 |
| Operations | 287 | 287 |
| Administrative operations | 126 | 126 |
| Functional SHA-256 | `d6a6f61a6b73f3fce3d1ac056b343ebc9409e38c69af3048661421076cd72d9f` | `d6a6f61a6b73f3fce3d1ac056b343ebc9409e38c69af3048661421076cd72d9f` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- none

Machine-readable evidence: [`openapi-diff-1.8.0-to-1.9.0.json`](openapi-diff-1.8.0-to-1.9.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
