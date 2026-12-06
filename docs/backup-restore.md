# Backup and recovery

A database dump alone cannot restore Melodee. A recovery point must contain the
database, the private API state volume (identity, keys and protected objects),
every registered library/artwork volume with its `.melodee-volume` marker, the
exact configuration/TLS material and the distribution/component identity.

`scripts/recovery.py` implements the supported procedure. It quiesces writers,
captures all of those, writes a self-describing manifest with SHA-256 checksums,
marks the point `incomplete` until every artifact is complete, and refuses to
restore an incomplete or corrupt point. It never writes to the source
installation or the source backup and always restores into a **new** Compose
project with new host paths.

## Create a recovery point

```sh
# Linux host, repository checkout, private .env already configured.
python3 scripts/recovery.py backup \
  --project melodee \
  --library "$(grep '^MELODEE_LIBRARY_PATH=' .env | cut -d= -f2-)" \
  --tls     "$(grep '^MELODEE_TLS_PATH=' .env | cut -d= -f2-)" \
  --dest /backups/melodee-$(date -u +%Y%m%dT%H%M%SZ)
```

If the default Compose file, name or volume names differ, pass `--env-file`,
`--compose` (repeatable), `--api-volume`, `--postgres-service` or `--db-name`.
The command prints the schema state, volume marker and row counts. Restart the
API automatically when the backup completes.

For an external database the command reads `MELODEE_DATABASE_MODE` and the
configured admin URL from `.env`, and uses the one-shot client image described
below. It stops only the Melodee API writer; the external server keeps running
and its owner-managed backups/PITR are unaffected. The recovery point records the
database mode, credential-free target and server major, not the URL or password.

Requirements and limits:

- The command stops the API (the application writer) and confirms it is stopped
  before dumping. It does not stop external writers you added; do not run
  ingestion or catalog edits during the capture window.
- It archives whole host paths and volumes. Plan free space for database dump +
  library + API volume; the manifest records free bytes at capture time.
- It includes private keys and secrets (TLS key, `.env`, provider credentials).
  The backup directory is mode 0700 and files 0600. Encrypt it at rest and copy
  it off-host; the command does not transfer it. Never put a recovery point in
  Git or a public issue.
- A database dump is not a substitute for PostgreSQL PITR. RPO is the last
  successful complete recovery point; RTO is dominated by restoring the dump and
  copying the media volumes. Measure it on your own data size; the qualification
  run records only a synthetic size and is not a scale claim.
- External mode also requires a `pg_dump`/`pg_restore` client at the server major
  or newer. Set `MELODEE_DB_CLIENT_IMAGE` to an immutable official PostgreSQL
  client image (for example `postgres:18-bookworm@sha256:...`). Preflight and
  backup refuse a client older than the actual server; they never start the
  bundled PostgreSQL service just to obtain tools.
- External backups target only the configured Melodee database. They do not dump
  all databases, dump server roles, read the PostgreSQL filesystem or require
  cluster-wide administrator access. Server-level backups remain the owner's
  responsibility.

## Verify and retrieve

```sh
python3 scripts/recovery.py verify --backup /backups/melodee-2026...
```

This re-hashes every recorded artifact, checks completeness and rejects
unrecorded files. Keep at least one independent off-host copy (`rsync`, object
storage with versioning, or your backup product); a checksum proves integrity,
not that a second copy exists.

## Restore into a separate fresh environment

Stop the old environment first if the restored one will use the same host port.
The restored project, database container, volumes and host paths must be new.

```sh
python3 scripts/recovery.py restore \
  --backup /backups/melodee-2026... \
  --dest-dir /srv/melodee-restore \
  --project melodee-restore \
  --library /srv/melodee-restore/library \
  --inbound /srv/melodee-restore/library/inbound \
  --tls     /srv/melodee-restore/tls
```

The restore validates the recovery point **before creating anything**, refuses
an existing Compose project, restores the dump with `pg_restore --exit-on-error`
into a fresh database, extracts the API state volume and library (including the
marker), starts the stack, requires `/readyz`, runs
`migrate --check --require-current`, and compares the volume marker and row
counts with the recovery point. The source backup is read-only.

The restored environment gets a new database password. Account sessions,
favorites, ratings, playlists, history, artwork and media remain valid because
database state, identity state and media are restored together. Changing the
hostname is refused: the WebAuthn/session origin would change and needs a
separately qualified origin migration. To restore on a new hostname, issue new
TLS material and follow that migration procedure; do not silently reuse old
credentials.

### External database restore

External restore never creates or drops a database or role. The installation
owner must pre-provision a new, empty target database on the external server and
a target runtime role, then supply the target admin/runtime URLs through
environment variables so they do not appear in process arguments:

```sh
export MELODEE_RESTORE_ADMIN_DATABASE_URL='postgresql://melodee_owner:CHANGE_ME@db.example.test:5432/melodee_restore?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem'
export MELODEE_RESTORE_APP_DATABASE_URL='postgresql://melodee_app:CHANGE_ME@db.example.test:5432/melodee_restore?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem'

python3 scripts/recovery.py restore \
  --backup /backups/melodee-2026... \
  --dest-dir /srv/melodee-restore \
  --project melodee-restore \
  --library /srv/melodee-restore/library \
  --inbound /srv/melodee-restore/library/inbound \
  --tls /srv/melodee-restore/tls \
  --target-database melodee_restore
```

The restore validates the recovery point and the target **before creating
anything**: the target must be empty (no Melodee migration ledger or public
objects), use a different database name from the source, be at the same or a
newer PostgreSQL major, and match the target URLs. It restores only that
database, applies the runtime grants inside it, restores the API state volume and
library, starts the stack against the external target, requires `/readyz`, checks
the schema and compares volume/row counts. It does not alter unrelated databases,
roles, the source backup or the source installation. `--target-client-image` can
override the recorded client; `--target-ca-dir` controls where the captured CA is
placed. `--set-env` may not override the database mode or URLs.

## What the qualification actually proved

`scripts/qualification.py` runs the same artifact format on a disposable
qualification stack and additionally checks authenticated journeys that
`recovery.py` does not (no admin token is available to the operator tool):
bearer account access, favorites, a 5-star rating, a playlist entry, listening
history, artwork derivative bytes, full media SHA-256 and a ranged `206` response
after restore. `scripts/recovery.py verify` was also run against that recovery
point. The operator `backup`/`restore` commands implement the same sequence and
manifest, but you must rehearse them on your own data size and host before
relying on them; a qualification result here is not a production-scale recovery
time claim. Results, exact image IDs and sizes are recorded under
`design/evidence/qualification/`.

## Failure behaviour

- Interrupted backup: the manifest stays `incomplete`; `verify`/`restore` refuse
  it. The previous complete point is untouched.
- Corrupt/missing dump, API volume, library, marker or config artifact: restore
  stops before creating the target.
- Missing/corrupt TLS key: capture fails; restore refuses a point without it.
- Never use `docker compose down -v`, `pg_restore --clean` against a live system
  or a copied marker to "fix" recovery.
- External restore to a missing, non-empty, same-named or mismatched target
  fails before writing. It never drops or recreates a database or role.

## Original database-only helper

`python3 scripts/system.py db-backup` remains for a quick private database dump
with a checksum. It is explicitly **not** a complete recovery point and must not
be used as the only backup.
