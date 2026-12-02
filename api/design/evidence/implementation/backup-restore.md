# Backup/restore evidence

Disposable PostgreSQL and two temporary local volumes only.

- Command: `bash scripts/dev-db.sh exec python3 scripts/backup_restore_test.py`
- Result: PASS, 16 compared rows.
- Fixture: Artist, Release, Track, membership, preferred media asset/location on
  volume 1, quarantined media asset/location on volume 2, failed Job, schedule +
  occurrence, ingestion operation + open review, account and active
  authentication-session state (digest only).
- Both volumes copied to new roots and mount paths remapped.
- Both media files and artwork matched their recorded SHA-256 digests.
- Restored audio/artwork passed `ffprobe`; the restored Track was found by a
  catalog title-key search.
- The restored `melodee-api` binary became ready (`/readyz` 200), returned the
  Track through authenticated search, and served a **206** ranged audio response.
- Compared canonical/job/schedule/review/auth/artwork rows were identical after
  `pg_dump`/`pg_restore`.

Not covered: production PITR/WAL, encryption, off-host copies, auth-session rows,
full search/playback smoke after restore, restore timing and
NAS snapshots. Production PITR remains an operator requirement.
