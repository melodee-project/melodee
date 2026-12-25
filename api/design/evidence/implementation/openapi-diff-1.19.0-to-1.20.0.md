# OpenAPI contract comparison

From **1.19.0** (`v1.19.0`) to **1.20.0**.

## Result

**120 functional change(s) detected.**

| Item | Previous | New |
|---|---|---|
| Contract version | 1.19.0 | 1.20.0 |
| Artifact SHA-256 | `1388d2a5ed0fe8297ec203e14fc5e8d19ebd9435eb524109f7cc84d9293f4d10` | `160715ea94cf5cbebcd3fbad53fcf26c35ffd0c8147d74974b400303200aaf9f` |
| Artifact bytes | 1,042,847 | 1,230,001 |
| Paths | 276 | 319 |
| Operations | 338 | 387 |
| Administrative operations | 167 | 216 |
| Functional SHA-256 | `02085f6e1e96a6690756a59adf10d53fc8ba673d93084493bd765293cd9bd160` | `4469df0ada4e9992111ba90e0c4d063ab88edb936c2a03be45d74e9701dd40bc` |

## Expected release-metadata changes

- `info.description`
- `info.version`
- `x-melodee-contract-provenance`

## Functional changes

- added operation DELETE /api/v1/admin/reports/curations/views/{view_id}
- added operation GET /api/v1/admin/artists/{artist_id}/curations
- added operation GET /api/v1/admin/curation-imports
- added operation GET /api/v1/admin/curation-imports/{import_id}
- added operation GET /api/v1/admin/curation-policies
- added operation GET /api/v1/admin/curation-references/{reference_id}
- added operation GET /api/v1/admin/curation-references/{reference_id}/curations
- added operation GET /api/v1/admin/curation-sources
- added operation GET /api/v1/admin/curation-sources/{source_id}
- added operation GET /api/v1/admin/curations
- added operation GET /api/v1/admin/curations/{curation_id}
- added operation GET /api/v1/admin/curations/{curation_id}/editions
- added operation GET /api/v1/admin/curations/{curation_id}/entries
- added operation GET /api/v1/admin/curations/{curation_id}/export
- added operation GET /api/v1/admin/releases/{release_id}/curations
- added operation GET /api/v1/admin/reports/acclaim
- added operation GET /api/v1/admin/reports/acclaim/{reference_id}
- added operation GET /api/v1/admin/reports/curation-missing
- added operation GET /api/v1/admin/reports/curations/appearances
- added operation GET /api/v1/admin/reports/curations/by-artist
- added operation GET /api/v1/admin/reports/curations/completion
- added operation GET /api/v1/admin/reports/curations/decade-genre
- added operation GET /api/v1/admin/reports/curations/missing-artists
- added operation GET /api/v1/admin/reports/curations/overlap
- added operation GET /api/v1/admin/reports/curations/overview
- added operation GET /api/v1/admin/reports/curations/progress
- added operation GET /api/v1/admin/reports/curations/sources
- added operation GET /api/v1/admin/reports/curations/views
- added operation PATCH /api/v1/admin/curation-sources/{source_id}
- added operation PATCH /api/v1/admin/curations/{curation_id}
- added operation POST /api/v1/admin/curation-imports
- added operation POST /api/v1/admin/curation-imports/{import_id}/apply
- added operation POST /api/v1/admin/curation-imports/{import_id}/cancel
- added operation POST /api/v1/admin/curation-policies/preview
- added operation POST /api/v1/admin/curation-references/{reference_id}/confirm-candidate
- added operation POST /api/v1/admin/curation-references/{reference_id}/merge
- added operation POST /api/v1/admin/curation-references/{reference_id}/reject-candidate
- added operation POST /api/v1/admin/curation-references/{reference_id}/split
- added operation POST /api/v1/admin/curation-sources
- added operation POST /api/v1/admin/curations/recalculate
- added operation POST /api/v1/admin/curations/reconcile
- added operation POST /api/v1/admin/curations/{curation_id}/archive
- added operation POST /api/v1/admin/curations/{curation_id}/editions/{edition_id}/activate
- added operation POST /api/v1/admin/curations/{curation_id}/entries/{entry_id}/split
- added operation POST /api/v1/admin/curations/{curation_id}/restore
- added operation POST /api/v1/admin/reports/curations/acquisition-plan
- added operation POST /api/v1/admin/reports/curations/views
- added operation PUT /api/v1/admin/curation-policies
- added operation PUT /api/v1/admin/curation-references/{reference_id}/preference
- changed operation GET /api/v1/admin/accounts/{account_id}/avatar
- changed operation GET /api/v1/admin/artworks
- changed operation GET /api/v1/artworks/{owner_kind}/{owner_id}
- changed operation GET /api/v1/profile/avatar
- changed operation GET /api/v1/public/profiles/{identifier}/avatar
- changed operation POST /api/v1/admin/accounts/{account_id}/avatar
- changed operation POST /api/v1/profile/avatar
- added schema Curation
- added schema CurationAcclaimContribution
- added schema CurationAcclaimExplanation
- added schema CurationAcclaimItem
- added schema CurationAcclaimReport
- added schema CurationAcquisitionPlan
- added schema CurationAcquisitionPlanItem
- added schema CurationAcquisitionPlanRequest
- added schema CurationAppearanceRow
- added schema CurationApplyBody
- added schema CurationByArtistRow
- added schema CurationCandidateDecision
- added schema CurationCandidateResult
- added schema CurationCard
- added schema CurationCardPage
- added schema CurationCompletionRow
- added schema CurationDecadeGenreRow
- added schema CurationEdition
- added schema CurationEntry
- added schema CurationEntryCounts
- added schema CurationEntryPage
- added schema CurationEntrySplitBody
- added schema CurationImportCreate
- added schema CurationImportCreated
- added schema CurationImportDetail
- added schema CurationImportDiagnostic
- added schema CurationImportEntry
- added schema CurationImportRow
- added schema CurationImportSummary
- added schema CurationMergeBody
- added schema CurationMetadata
- added schema CurationMissingArtistRow
- added schema CurationMissingReport
- added schema CurationMissingRow
- added schema CurationMutationResult
- added schema CurationOverlapRow
- added schema CurationOverview
- added schema CurationPolicy
- added schema CurationPolicyBody
- added schema CurationPolicyPreview
- added schema CurationPolicyStateCounts
- added schema CurationPreferenceBody
- added schema CurationProgressEvent
- added schema CurationProgressReport
- added schema CurationProgressRow
- added schema CurationReference
- added schema CurationReferenceCandidate
- added schema CurationReferenceMembership
- added schema CurationRepairRequest
- added schema CurationRepairResult
- added schema CurationRevisionBody
- added schema CurationSavedView
- added schema CurationSavedViewRequest
- added schema CurationSource
- added schema CurationSourceCreate
- added schema CurationSourceRow
- added schema CurationSourceUpdate
- added schema CurationSplitBody
- added schema CurationTarget
- added schema CurationUpdateBody
- added schema PortableCuration
- added schema QualificationPolicy
- changed schema AccountAvatar
- changed schema OwnerArtwork

Machine-readable evidence: [`openapi-diff-1.19.0-to-1.20.0.json`](openapi-diff-1.19.0-to-1.20.0.json).

The previous artifact remains recoverable from Git history at the referenced revision; it is not a supported public API version.
