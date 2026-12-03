# Regression test matrix

Every corrective defect is mapped to a deterministic test that fails on the
reviewed implementation and passes on the corrected working tree. Tests that need
PostgreSQL run under `scripts/dev-db.sh`; UI tests run under each component gate.

| Defect | Regression test | Command |
|---|---|---|
| DATA-16 out-of-tree streaming | `api_v1::stream_refuses_an_object_directory_replaced_by_a_symlink` | `bash api/scripts/dev-db.sh run --test api_v1 stream_refuses` |
| DATA-16 intermediate symlink in discovery | `ingest::source::tests::verified_source_rejects_an_intermediate_symlinked_directory` | `cargo test --lib ingest::source` |
| DATA-16/ NEW-07 final symlink + identity | `ingest::source::tests::verified_source_rejects_a_replaced_file_and_a_final_symlink` | `cargo test --lib ingest::source` |
| DATA-16 symlinked object parent/file read-write-delete | `storage::tests::symlinked_object_parents_cannot_escape_read_write_or_delete`, `symlinked_object_file_cannot_be_read_or_deleted_outside_the_volume` | `cargo test --test storage` |
| DATA-02 conflicting exact bytes enter review | `ingest::exact_bytes_with_conflicting_semantics_review_then_share_bytes_as_distinct_tracks` | `bash api/scripts/dev-db.sh run --test ingest exact_bytes_with_conflicting` |
| DATA-02 same bytes on distinct tracks / independent preferred assets | `database::exact_bytes_can_back_distinct_reviewed_tracks_with_independent_state` | `bash api/scripts/dev-db.sh run --test database exact_bytes_can_back` |
| DATA-02 shared object reclamation/move | storage shared-path tests plus `storage_locations_are_relative_shareable_and_advance_forward_only` | `bash api/scripts/dev-db.sh run --test database storage_locations_are_relative` |
| DATA-08 exact-byte membership fencing | `ingest::membership_commit_is_fenced_inside_its_own_transaction` | `bash api/scripts/dev-db.sh run --test ingest membership_commit_is_fenced` |
| DATA-08 grace-window success preserved | `database::job_runtime_observes_cancellation_and_times_out_safely` | `bash api/scripts/dev-db.sh run --test database job_runtime_observes` |
| DATA-11 instrumentation | `metrics` unit tests; benchmark emits `work` counters | `cargo test --lib metrics`; `cargo run --bin ingest-benchmark` |
| DATA-12 SSE reconnect/terminal | `admin-ui transport.sse.test.ts` (3 tests) | `npm --prefix admin-ui test -- transport.sse` |
| SEC-16 atomic recovery/device rollback | `auth_failure_recovery::{recovery_consumption_rolls_back_when_issuance_fails, device_approval_rolls_back_when_credential_issuance_fails}` | `bash api/scripts/dev-db.sh run --test auth_failure_recovery` |
| SEC-16 concurrent single redemption | `auth_failure_recovery::concurrent_recovery_redeems_the_one_time_link_exactly_once` | same |
| SEC-31 retired contact excluded; last identity refused | `database::retired_contacts_are_excluded_from_paths_admin_counts_and_bootstrap` | `bash api/scripts/dev-db.sh run --test database retired_contacts_are_excluded` |
| SEC-30 retired-only bootstrap | `database::bootstrap_ignores_retired_contacts_as_durable_authentication` | same |
| SEC-31 concurrent method removal | `database::concurrent_method_removal_cannot_remove_every_usable_path` | `bash api/scripts/dev-db.sh run --test database concurrent_method_removal` |
| SEC-31 sole passkey cannot be revoked | `database::passkey_public_keys_are_protected_files_with_revocable_credentials` | `bash api/scripts/dev-db.sh run --test database passkey_public_keys` |
| SEC-04 behavioral admin matrix + unclassified-route control | `security::every_published_admin_operation_is_behaviorally_authorized` | `bash api/scripts/dev-db.sh run --test security every_published_admin` |
| SEC-05 stale/automation step-up | `security::sensitive_admin_mutations_require_recent_interactive_proof` | `bash api/scripts/dev-db.sh run --test security sensitive_admin` |
| SEC-03/SEC-18 limited token authority | `api_v1::limited_token_never_advertises_or_reaches_account_administration` | `bash api/scripts/dev-db.sh run --test api_v1 limited_token` |
| SEC-20 listener/MQL scopes | `api_v1::automation_scopes_reach_jobs_collection_and_listener_state` | `bash api/scripts/dev-db.sh run --test api_v1 automation_scopes_reach` |
| SEC-33 cookie-refresh CSRF | `api_v1::browser_refresh_rotates_the_cookie_without_exposing_a_bearer` | `bash api/scripts/dev-db.sh run --test api_v1 browser_refresh` |
| SEC-33 object ownership | `object_ownership` suite (3 tests) | API gate `suite:object_ownership` |
| SEC-11 trusted proxy spoofing | `http::api::tests::forwarding_headers_are_trusted_only_from_configured_proxies`; `config::tests::trusted_proxy_networks_parse_and_match` | `cargo test --lib forwarding`; `cargo test --lib trusted_proxy` |
| SEC-13 device attempt budget | `database::device_attempt_budget_is_atomic_under_concurrency` | `bash api/scripts/dev-db.sh run --test database device_attempt_budget` |
| SEC-15 JWKS refresh cooldown/single-flight | `auth::google::tests::{jwks_is_cached_and_key_rotation_refreshes_once, concurrent_unknown_key_ids_trigger_one_forced_refresh}` | `cargo test --lib auth::google` |
| SEC-21 private artwork/share bypass + 304 cache | `api_v1::private_playlist_artwork_requires_owner_or_explicit_share` | `bash api/scripts/dev-db.sh run --test api_v1 private_playlist_artwork` |
| SEC-10/NEW-05 HSTS inheritance | `tests/test_edge_routing.py::test_hsts_survives_location_level_add_header_directives` | `PATH=<nginx-wrapper> python3 -m unittest tests.test_edge_routing` |
| SEC-26 test credentials absent from release | `cargo build --release` then string scan; debug-only cfg | see `SECURITY-VERIFICATION.md` |
| SEC-07 fallback lease renewal | `auth-ui session-protocol.test.ts::renews the fallback lease across a response slower than the lease` | `npm --prefix admin-ui test -- session-protocol` |
| PROD-24/NEW-01 source hashing agreement | `tests/test_provenance_identity.py` (3 tests) | `python3 -m unittest tests.test_provenance_identity` |
| PROD-05/PROD-07/NEW-02 legacy wire compatibility | `api_v1::legacy_10x_requests_remain_wire_compatible`, `published_contract_documents_search_and_session_shapes` | `bash api/scripts/dev-db.sh run --test api_v1 legacy_10x` |
| NEW-03 single mail instrumentation | `tests/test_system.py::test_auth_mail_delivery_instrumentation_has_one_owner` | `python3 -m unittest tests.test_system.SystemTests.test_auth_mail_delivery_instrumentation_has_one_owner` |
| NEW-04 debug logging removed | source scan for `MELODEE_DEBUG_ADMIN` (no matches) | `grep -rn MELODEE_DEBUG_ADMIN api/src` |
| NEW-06/ PROD-34 status truthfulness | updated `STATUS.md` and this evidence package | documentation review |

## Negative controls

- The admin authorization matrix fails if an administrative operation lacks a
  runtime scope/interactive-only classification or a capability gate.
- The contract test fails if the OpenAPI inventory and runtime decision table
  diverge.
- The provenance test fails if an included source byte changes and passes when an
  excluded documentation/design file changes.
- The storage tests fail if a symlinked parent or final component is followed.

## Independent-script replays (adapted path only; originals preserved)

- SEC-07: an adapted copy of the reviewer's `session_lease_race.mjs` (same 100 ms
  lease and 250 ms first operation, importing the current
  `auth-ui/src/shared/session-protocol.ts`) produced `rotations: 1`, first
  outcome `performed:true`, second `performed:false`. The reviewed implementation
  produced two rotations under the same input.
- DATA-12: the reviewer's `sse_reconnect_check.mjs` assumes the old single-source
  behavior. With the current transport it observes `instances: 2` after retry and
  a fresh source with one listener per event; the script emits `terminal` on the
  abandoned source, which is now intentionally ignored. The corrected terminal
  path is covered by `transport.sse.test.ts` (terminal on the current source
  delivers the final snapshot and creates no new instance).
