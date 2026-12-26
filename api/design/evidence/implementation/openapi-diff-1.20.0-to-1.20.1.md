# OpenAPI contract comparison

From **1.20.0** (`v1.20.0`) to **1.20.1**.

## Result

**No functional wire-contract changes.** Paths, operations, request/response schemas, authentication, authorization, pagination, error contracts and streaming behaviour are identical after release metadata is excluded.

| Item | Previous | New |
|---|---|---|
| Contract version | 1.20.0 | 1.20.1 |
| Artifact SHA-256 | `160715ea94cf5cbebcd3fbad53fcf26c35ffd0c8147d74974b400303200aaf9f` | `e8a88d2e3fcffeb7d77cd88570d60dd852378c1bb0dd91eedf24712a80bb00e6` |
| Artifact bytes | 1,230,001 | 1,229,953 |
| Paths | 319 | 319 |
| Operations | 387 | 387 |
| Administrative operations | 216 | 216 |
| Functional SHA-256 | `4469df0ada4e9992111ba90e0c4d063ab88edb936c2a03be45d74e9701dd40bc` | `4469df0ada4e9992111ba90e0c4d063ab88edb936c2a03be45d74e9701dd40bc` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- none

Machine-readable evidence: [`openapi-diff-1.20.0-to-1.20.1.json`](openapi-diff-1.20.0-to-1.20.1.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
