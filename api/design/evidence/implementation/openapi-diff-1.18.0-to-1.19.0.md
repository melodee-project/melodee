# OpenAPI contract comparison

From **1.18.0** (`v1.18.0`) to **1.19.0**.

## Result

**12 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.18.0 | 1.19.0 |
| Artifact SHA-256 | `46cd07dcd63431fba34b412c2fdc867dfb03f42d928f3538e9607839cb936fe3` | `1388d2a5ed0fe8297ec203e14fc5e8d19ebd9435eb524109f7cc84d9293f4d10` |
| Artifact bytes | 1,032,807 | 1,042,847 |
| Paths | 274 | 276 |
| Operations | 336 | 338 |
| Administrative operations | 165 | 167 |
| Functional SHA-256 | `4c4cbf2deb7ab69c9a9e6f84cd8875b7b59b545d9f1fc5f698ec2bd3005e01fc` | `02085f6e1e96a6690756a59adf10d53fc8ba673d93084493bd765293cd9bd160` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation GET /api/v1/admin/reports/highlights
- added operation PUT /api/v1/admin/configuration/purge-extensions
- added schema ArtistHighlight
- added schema PurgeExtensionsSetting
- added schema ReleaseHighlight
- added schema ReportHighlights
- added schema TrackHighlight
- added schema UpdatePurgeExtensionsRequest
- changed schema ArtworkSearchTarget
- changed schema CreateArtistRelationshipRequest
- changed schema ReleaseEditRequest
- changed schema TrackReleaseEditRequest

Machine-readable evidence: [`openapi-diff-1.18.0-to-1.19.0.json`](openapi-diff-1.18.0-to-1.19.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
