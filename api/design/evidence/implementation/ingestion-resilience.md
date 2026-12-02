# Ingestion and normalization resilience

Disposable PostgreSQL, generated media and temporary volumes only.

| Failure/condition | Evidence | Result |
|---|---|---|
| Corrupt audio | `tests/media.rs::malformed_and_truncated_inputs_are_rejected`; ingest invalid-source test | rejected/review, no publication |
| Unsupported codec/no audio | media inspection tests | rejected |
| Empty file | `corrupt_empty_and_missing_sources_are_reviewed_without_partial_release` | no partial Release/assets |
| Missing file during processing | same ingest test | rejected/review |
| Contradictory metadata | `contradictory_sidecar_evidence_is_reviewed_not_guessed` | review, no guess |
| Missing required metadata | `required_field_failure_is_retained_for_review_without_fabrication` | review |
| Unicode/quotes/punctuation in path/title | `unicode_quoted_source_paths_publish_without_corruption` | published unchanged |
| Duplicate recordings/reimport | flagship ingest test + concurrent convergence | reused identities/bytes |
| Interrupted normalization | media subprocess timeout/cancellation unit tests | child killed/reaped; profile re-verified |
| Worker cancellation | pipeline `IngestError::Cancelled` + handler mapping | cancelled; no preflight partial Release |
| Application/job crash | lease/heartbeat/epoch fencing tests in jobs_flow/database | retry safe, stale attempt fenced |
| Locked/missing volume | `tests/storage.rs::locked_or_missing_volume_refuses_writes` | refuses writes |
| Stale owner epoch | storage test | refuses publish/reclaim |
| Interrupted staging | storage test | recovered staging bytes |
| Quarantine | API quarantine/release test | unplayable, bytes retained |
| Concurrent related ingestion | `concurrent_imports_converge_on_one_identity` | one identity |
| Idempotent replay | API ingest replay test | no duplicate rows |
| Atomic publication | storage atomic rename/digest tests | visible only after verified publish |

## Gaps not yet automated

- Actual read-only filesystem and ENOSPC injection during publication/normalization.
- PostgreSQL restart/connection loss during an in-flight ingest.
- Embedded artwork extraction and oversized embedded artwork.
- Long-path and duplicate-basename filesystem cases.
- Physical subprocess termination on NFS/stale handles.
- Full worker crash between file publish and database commit.

These require dedicated failure-injection or host-level qualification; they are not
claimed as covered by the synthetic tests above.
