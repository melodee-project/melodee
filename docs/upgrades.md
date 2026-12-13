# Upgrades and rollback

Migrations are forward-only and each migration commits in one transaction with
its ledger row (`api/src/store/migrate.rs`). **Restarting an older container does
not reverse a migration.** Upgrades are qualified around a coherent recovery
point and an explicit schema compatibility check; rollback is a full recovery
point restore into a compatible environment, not a container downgrade.

## Supported release upgrade

```sh
# 0. Record the current release identity.
python3 scripts/system.py status
python3 scripts/candidate.py verify --manifest <candidate.json>   # local candidate only

# 1. Create and verify a coherent recovery point (quiesces the API).
python3 scripts/recovery.py backup --project melodee \
  --library /srv/melodee/library --tls /srv/melodee/tls \
  --dest /backups/pre-upgrade-$(date -u +%Y%m%dT%H%M%SZ)
python3 scripts/recovery.py verify --backup /backups/pre-upgrade-...

# 2. Compatibility check against a COPY of the database before touching the
#    live one. `migrate --check` never writes; it refuses an edited migration
#    (checksum mismatch) and any applied version the target binary does not know.
python3 scripts/system.py preflight --candidate
docker compose run --rm --no-deps api migrate --check

# 3. Pull the selected distribution's immutable images.
python3 scripts/system.py pull --candidate

# 4. Apply migrations with the API writer stopped, then prove current schema.
docker compose stop api
docker compose run --rm --no-deps api migrate
docker compose run --rm --no-deps api migrate --check --require-current

# 5. Start and verify the product.
python3 scripts/system.py start --candidate
python3 scripts/system.py ready
python3 scripts/system.py smoke
```

`migrate --check` is also safe on a restored copy or a read replica of the
recovery point. A pending migration is not evidence of corruption: apply it
inside a maintenance window with the recovery point retained.

### Interrupted migration

Every migration's statements and its `schema_migration` row commit together. If
the process is killed mid-migration, PostgreSQL rolls that migration back and
no ledger row is written; restarting the migration re-applies it from a
determinable pre-migration state. Qualification exercised this on a disposable
PostgreSQL 17.6 cluster by forcing the embedded index migration (`0057`) to wait
on a conflicting `ACCESS EXCLUSIVE` lock, killing the migration at the lock wait,
then resuming. Evidence is under
`design/evidence/qualification/`.

An interruption **between** migrations leaves earlier migrations applied and
later ones pending; restart is safe. An interruption during a long
`CREATE INDEX` blocks writers while it runs; see the measured lock/interruption
results before scheduling a maintenance window on a large library.

### Schema-incompatible old binary

A binary refuses a database that has an applied migration it does not contain
(`UnknownAppliedVersion`) and refuses an edited migration text
(`ChecksumMismatch`). It will not silently serve an older schema contract.
Therefore:

- Do not point an old container at a migrated database.
- Do not "roll back" by retagging images.
- Keep the old images/lock available only for building the **restore** target
  with the matching schema state.

## Rollback / recovery

When the new candidate fails after migration, the supported rollback is:

1. Stop the failed environment (keep its volumes and recovery point).
2. Restore the pre-upgrade recovery point into a **fresh** project/paths using
   the exact old distribution identity (see [backup and recovery](backup-restore.md)).
3. Verify schema/current, volume marker, account access, media hashes and
   playback on the restored environment.
4. Cut over DNS/clients deliberately; keep the failed environment for analysis.

```sh
python3 scripts/recovery.py restore --backup /backups/pre-upgrade-... \
  --dest-dir /srv/melodee-rollback --project melodee-rollback \
  --library /srv/melodee-rollback/library \
  --inbound /srv/melodee-rollback/inbound \
  --tls /srv/melodee-rollback/tls
```

Never run `docker compose down -v`, `pg_restore --clean` against the live
database, or recreate a volume to "roll back".

## External PostgreSQL in the upgrade path

The application upgrade is the same in both modes: identify target images, create
and verify a recovery point, quiesce the API, check and apply the compiled
migrations against the configured database, start the selected images, then run
readiness and smoke checks. In external mode:

- `MELODEE_DATABASE_MODE=external` and the configured URLs select the target
  database; `preflight` validates the actual server, role, permissions and client
  major before the maintenance window.
- Melodee never stops, recreates or upgrades the external PostgreSQL server as a
  side effect. Its server version, replication, tuning and server-level backups
  remain the owner's responsibility.
- The pre-upgrade recovery point (`recovery.py backup`) captures only the Melodee
  database, API state and registered storage. Keep the owner's independent
  server-level backup/PITR as the outer recovery guarantee.
- The restore drill targets a separately provisioned empty database (see
  [backup and recovery](backup-restore.md#external-database-restore)); it never
  overwrites the live external database.
- The PostgreSQL client image must match the external server major. The
  distribution's pinned PostgreSQL 17 image is a valid client for a 17 server;
  a newer server needs `MELODEE_DB_CLIENT_IMAGE` for that major.

Rollback is still a restore of the pre-upgrade recovery point into a fresh,
compatible environment, not an automatic schema downgrade or a PostgreSQL
downgrade.

## PostgreSQL major upgrades

A PostgreSQL major-version change is not covered by the migration runner. In
bundled mode it requires a separate dump/restore procedure into a new cluster,
schema compatibility verification with the same API version and a full
qualification run. It is not automated by the distribution. In external mode it
is an owner operation on the existing external server, subject to the owner's own
maintenance, backup and compatibility checks.

## Qualification evidence and limits

The remediation branch qualified migration locking and interruption on a
disposable PostgreSQL 17.6 cluster with 200,000 synthetic listening events
(stated size, not production scale). The same candidate image and embedded
migration set were used. The prior candidate used for this evidence was a local,
unpublished build rather than a published prior release; the pending-migration
path was therefore exercised by re-applying the embedded `0057` migration and is
labelled as such. Do not present a same-candidate no-op upgrade as a
previous-to-next release qualification. See
`design/evidence/qualification/` for the
literal measurements and replay commands.
