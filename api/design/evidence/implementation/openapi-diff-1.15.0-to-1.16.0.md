# OpenAPI contract comparison

From **1.15.0** (`v1.15.0`) to **1.16.0**.

## Result

**22 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.15.0 | 1.16.0 |
| Artifact SHA-256 | `8845ba3baac4e8615f55b4a8cf24433c73d53b21eb9eaf2246f0d38ea1c949b9` | `a22bf649e500dc61e2d010eae4fb0c80bc4d04a8d686d3501de6f89c39144360` |
| Artifact bytes | 886,753 | 911,768 |
| Paths | 246 | 250 |
| Operations | 303 | 309 |
| Administrative operations | 134 | 140 |
| Functional SHA-256 | `8af0e1a6f6da69cac8ae9792891bb819c94818beea0ca09a0482c942adc0213e` | `55bf4b81e81055932490c45bf5b2f08a5c85a19290f2dfa973bbf3d8def9782d` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation DELETE /api/v1/admin/releases/{release_id}/aliases/{alias_id}
- added operation GET /api/v1/admin/ingest/sidecar-inspector
- added operation GET /api/v1/admin/releases/{release_id}/aliases
- added operation PATCH /api/v1/admin/releases/{release_id}/aliases/{alias_id}
- added operation POST /api/v1/admin/ingest/sidecar-inspector/parse
- added operation POST /api/v1/admin/releases/{release_id}/aliases
- added schema ReleaseAlias
- added schema ReleaseAliasPage
- added schema SearchCounts
- added schema SidecarFormat
- added schema SidecarInspectionDiagnostic
- added schema SidecarInspectionDiagnostics
- added schema SidecarInspectionField
- added schema SidecarInspectionFile
- added schema SidecarInspectionMetric
- added schema SidecarInspectionOutcome
- added schema SidecarInspectionParser
- added schema SidecarInspectionReport
- added schema SidecarInspectionSection
- added schema SidecarInspectorManifest
- changed schema ReleaseDetail
- changed schema Search

Machine-readable evidence: [`openapi-diff-1.15.0-to-1.16.0.json`](openapi-diff-1.15.0-to-1.16.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
