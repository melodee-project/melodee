# Storage failure and recovery evidence

| Condition | Evidence | Result |
|---|---|---|
| Locked/missing volume refuses writes | `tests/storage.rs::locked_or_missing_volume_refuses_writes` | no write/fallback |
| Stale owner epoch | `tests/storage.rs::stale_owner_epoch_cannot_publish_or_reclaim` | refused |
| Interrupted staging | `tests/storage.rs::interrupted_staging_files_are_recovered_with_a_grace_period` | bounded recovery |
| Path escape | `tests/storage.rs::reclaim_refuses_paths_outside_the_object_root` | refused |
| Missing mount startup | `startup_volume_loader_opens_mounted_volumes_and_skips_missing_mounts` | skipped, no fallback |
| Target volume unavailable during move | `move_job_refuses_unavailable_target_without_partial_state` | move job not succeeded; source verified location remains; no partial target state |
| OS file-size write failure | `size_limited_write_does_not_publish_a_partial_object` (subprocess `RLIMIT_FSIZE`) | no visible partial object |
| Read-only staging directory | `read_only_staging_rejects_publication_without_visible_partial_assets` | publication fails `storage.io`; no visible object |
| Quarantine/release | API quarantine test | unplayable/restored without byte deletion |
| Atomic publish/digest | storage tests | publish only after verify/rename |

## Not covered

- Actual ENOSPC: no small disposable mount/quota was authorized or available;
  the subprocess file-size failure exercises the same write-error cleanup path but
  is not ENOSPC;
  read-only staging is covered by the permission test above.
- Mount-level read-only filesystem; the chmod test is OS-level permission
  failure, not a read-only mount.
- NAS/NFS latency, mount loss/recovery, stale handles.
- Multi-process unlink/lease races.
- Operator retry after target recovery (the API supports retry; this test only establishes no partial state).
- Backup/restore of full volumes (separate small rehearsal exists).
