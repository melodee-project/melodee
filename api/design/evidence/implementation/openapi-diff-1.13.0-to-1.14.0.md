# OpenAPI contract comparison

From **1.13.0** (`v1.13.0`) to **1.14.0**.

## Result

**5 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.13.0 | 1.14.0 |
| Artifact SHA-256 | `878a2aee90edaae99712b4a678e087bc590cd14649b8f0ebdb94dd78dbab0ae1` | `e1c94b77e850eecb950237bd7ea58475fa6114b6926bc6be4901de0a3fd489a8` |
| Artifact bytes | 849,484 | 854,202 |
| Paths | 242 | 243 |
| Operations | 296 | 297 |
| Administrative operations | 133 | 134 |
| Functional SHA-256 | `d648f90faa454a4c04d48e1eded13ef5731adb5f3c8b933b2ae4ab23b9e6929c` | `8d92cd6a3adf2b54fc6dcb915be24f162b8c8e27e237cab9518a43fa6a53f02e` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation POST /api/v1/admin/storage/inbound/actions
- added schema InboundAction
- added schema InboundActionBody
- changed schema InboundIngestState
- changed schema InboundLatestScan

Machine-readable evidence: [`openapi-diff-1.13.0-to-1.14.0.json`](openapi-diff-1.13.0-to-1.14.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
