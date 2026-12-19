# Disposable administrative fixtures

These are test-only conditions, not production endpoints. They let CLI/Admin
clients exercise the published administrative contract without production data or
external providers.

| Condition | Fixture | Verification |
|---|---|---|
| Failed job | Enqueue a Cleanup job, set state failed | `admin_fixture_matrix_covers_failed_retry_and_asset_lock_lifecycle` |
| Second mounted volume | `Harness` registers a second temporary local `Volume` | storage move/enqueue-move tests |
| Alternate preferred asset | Insert a second available asset/location for one Track | `explicit_preferred_switch_preserves_identity_and_favorite_without_auto_upgrade` |
| Open review | Create a durable review through `review_store::record_review` | `admin_catalog_reviews_locks_merge_and_classification_are_capability_gated` |
| Provider circuit | Five synthetic failures for `provider.example` | `provider_circuit_admin_can_list_and_reset_an_open_host` |
| Provider artwork host | Loopback axum server + explicit harness artwork allowlist | `provider_artwork_fetch_is_allowlisted_bounded_and_imported` |
| Provider artwork URL policy | Empty allowlist + public URL policy | `provider_artwork_fetch_is_enabled_without_an_allowlist_and_rejects_non_public_targets` |
| Asset lock | PUT/DELETE `/admin/tracks/{id}/asset-lock` | `admin_fixture_matrix_covers_failed_retry_and_asset_lock_lifecycle` |
| Schedule with occurrence | Schedule → run-due → retire | `admin_job_controls_schedules_and_capability_are_enforced` |
| Quarantined asset | Quarantine/release an ingested asset | `quarantined_asset_is_unplayable_without_deleting_locations_and_can_be_released` |

Rules:

- All fixtures use disposable PostgreSQL and temporary local volumes.
- No test-only route is added to production.
- Provider artwork tests use loopback with an explicit host allowlist unless they
  exercise the public-URL policy; no external network is required.
- Capabilities are granted through the normal durable capability store; automation
  scopes are issued through the published token API.
- Test cleanup drops the disposable database and removes temporary volumes.

The deterministic administrative inventory is
[admin-operation-inventory.md](../design/evidence/implementation/admin-operation-inventory.md).
