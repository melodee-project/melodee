# DATA-17 locally achievable storage failures (2026-12-02)

All tests use disposable directories/volumes; no host storage configuration was
changed.

| Scenario | Evidence |
|---|---|
| Read-only staging | `storage::read_only_staging_rejects_publication_without_visible_partial_assets` PASS |
| Size-limited / interrupted write | `storage::size_limited_write_does_not_publish_a_partial_object` PASS |
| Abrupt termination during staging | `storage::abrupt_termination_during_staging_leaves_no_visible_object_and_recovers` PASS |
| Abrupt exit after publish | `storage::abrupt_exit_immediately_after_publish_leaves_a_complete_reusable_object` PASS |
| Mount disappearance | `storage::mount_loss_does_not_write_into_the_underlying_directory` PASS |
| Marker loss / changed identity | `storage::post_startup_marker_loss_refuses_publication_and_recovers`, `identity_verification_and_readiness_recover_after_marker_loss` PASS |
| Symlink/file replacement escape | symlinked parent/file and concurrent shard replacement tests PASS |
| Disk full | `storage::disk_full_publication_fails_without_visible_object` PASS on a 1 MiB tmpfs in an isolated user/mount namespace (`unshare -Ur -m`, `TMPDIR` on the tmpfs, `MELODEE_DISK_FULL_TEST=1`); 2 MiB publication returns `storage.io` and leaves no object |
| Permission failure | `read_only_staging...` on mode 0555 plus the edge boundary journey permission-failure/recovery PASS |

Remaining external: representative NFS/NAS root-squash, stale-handle and
reconnect profiles. No NAS qualification is claimed.
