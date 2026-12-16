# OpenAPI contract comparison

From **1.12.0** (`v1.12.0`) to **1.13.0**.

## Result

**7 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.12.0 | 1.13.0 |
| Artifact SHA-256 | `76cf84802120d6f33c807523c82bdf8dee860212b070397725aa5943ab821f37` | `878a2aee90edaae99712b4a678e087bc590cd14649b8f0ebdb94dd78dbab0ae1` |
| Artifact bytes | 838,425 | 849,484 |
| Paths | 241 | 242 |
| Operations | 295 | 296 |
| Administrative operations | 132 | 133 |
| Functional SHA-256 | `171bf865ab04bd9d0d54f8bcf828a6715e7b3cd9cacf0157084b42899f209038` | `d648f90faa454a4c04d48e1eded13ef5731adb5f3c8b933b2ae4ab23b9e6929c` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation GET /api/v1/admin/storage/inbound/reviews
- added schema InboundIngestState
- added schema InboundLatestScan
- added schema InboundReviewEntry
- added schema InboundReviewItem
- added schema InboundReviewReasonCount
- added schema InboundReviewSummary

Machine-readable evidence: [`openapi-diff-1.12.0-to-1.13.0.json`](openapi-diff-1.12.0-to-1.13.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
