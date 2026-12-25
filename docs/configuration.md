# Configuration, storage and providers

The root `.env` is Compose interpolation input. `configure` writes it privately
(0600); never commit it or paste rendered Compose config into issue reports. The
helper accepts literal values without quoting, whitespace, expansion or shell
syntax; it does not source `.env`. The supported topology is one HTTPS hostname,
one IPv4 bind address and one host.

| Key | Meaning |
| --- | --- |
| `COMPOSE_PROJECT_NAME` | Compose resource namespace; default `melodee`. Never change it to recover missing data. |
| `MELODEE_HOSTNAME` | Lowercase DNS hostname; origin, TLS, WebAuthn and the CLI target. |
| `MELODEE_BIND_IP` | Host interface for HTTPS; default loopback `127.0.0.1`. |
| `MELODEE_DATABASE_MODE` | `bundled` (default when absent) or `external`. Selects the supported database topology explicitly. |
| `MELODEE_DB_PASSWORD` | Bundled mode: generated 64-hex bootstrap/administrative secret; used only by PostgreSQL initialisation, the one-shot migration step and operator backup/restore. Never given to the long-running API. In external mode the value is generated only for Compose interpolation and is never sent to the external server. |
| `MELODEE_APP_DB_PASSWORD` | Bundled mode: independently generated 64-hex secret for the restricted `melodee_app` runtime role. Configuration is refused if it equals the bootstrap secret. Unused by the external server. |
| `MELODEE_DB_ADMIN_URL` | External mode only: literal PostgreSQL URL for the migration/bootstrap/backup role. Never printed or passed in process arguments. |
| `MELODEE_DB_APP_URL` | External mode only: literal PostgreSQL URL for the restricted long-running API role. Must name the same database as the admin URL. |
| `MELODEE_DB_CLIENT_IMAGE` | External mode: optional immutable `repository@sha256:...` PostgreSQL client image used for backup/restore and client-version checks. Must match or exceed the server major. |
| `MELODEE_DB_TLS_CA_PATH` | Optional host directory mounted read-only at `/etc/melodee-db` for a private PostgreSQL CA. Default `./config/db`. |
| `MELODEE_STORAGE_GID` | Numeric host group the non-root API joins to write storage. Defaults to the operator's primary gid; set it to the NAS/mount group. |
| `MELODEE_LIBRARY_PATH` | Host path mounted at `/media/library`. |
| `MELODEE_INBOUND_PATH` | Host path mounted at `/media/inbound`, the sibling of the library mount (ADR-0047). |
| `MELODEE_TLS_PATH` | Host directory with `fullchain.pem` and `privkey.pem`; read-only in the edge. |
| `MELODEE_CLI_PATH` | Private host workspace mounted at `/workspace` only for the CLI. |
| `MELODEE_ARTWORK_MAX_BYTES` | Maximum source image bytes for artwork uploads, account avatars and fetched artwork; 1–536870912, default `52428800` (50 MiB). Forwarded to the API and bundled edge; keep any external proxy at least this large. |
| `MELODEE_CA_FILE` / `MELODEE_CA_BUNDLE` | Optional host-only launcher input: absolute path to a read-only PEM certificate bundle for a private CA. Not stored in `.env`; see [CLI](cli.md). |
| `MELODEE_AUTO_INGEST_DELETE_VIDEOS` | Automatic ingestion: delete video files from a watched drop folder that also contains music files. A folder with videos and no music anywhere beneath it is ignored. Default `true`; set `false` to leave videos in place. |
| `MELODEE_DROP_JANITOR_ENFORCE` | Drop janitor (ADR-0067): enable the destructive enforce phase. Default `false` (report-only). Enforce is an owner decision after reviewing the dry-run report; the first enforce run is never automatic. A queued run can only narrow this setting, never widen it. |
| `MELODEE_DROP_JANITOR_SETTLE_SECS` | Drop janitor quiescence settle window in seconds. A directory is eligible only after its files have been quiet for this long and a previous janitor report observed the same signature. Default `300`; bounded to `0`–`86400`. |
| `MELODEE_DROP_JANITOR_SIDECAR_EXTENSIONS` | Comma-separated sidecar extensions the janitor classifies as residue (never authorization on their own). Defaults include `nfo`, `sfv`, `m3u`, `cue`, `log`. |
| `MELODEE_DROP_JANITOR_RESIDUE_EXTENSIONS` | Comma-separated image-residue extensions harvested (ADR-0066) before a verified residue directory is reclaimed. Defaults include `jpg`, `jpeg`, `png`, `webp`. |
| `MELODEE_DROP_JANITOR_REPORT_ONLY_EXTENSIONS` | Comma-separated non-media extensions the janitor never auto-deletes. Defaults include `pdf`, documents and `.resume`. |
| `MELODEE_CURATION_FETCH_ENABLED` | Curation document fetch kill switch; default `true`. Public HTTPS policy and redirect/pagination revalidation still apply. |
| `MELODEE_CURATION_FETCH_ALLOWED_HOSTS` | Optional comma-separated host allowlist for Curation document fetching. Empty allows public HTTPS hosts; a loopback host must be explicitly allowlisted (used by controlled tests). |
| `MELODEE_CURATION_FETCH_MAX_PAGE_BYTES` | Per-page decoded document bound; default `5242880` (5 MiB). |
| `MELODEE_CURATION_FETCH_MAX_TOTAL_BYTES` | Per-run decoded document bound; default `31457280` (30 MiB). |
| `MELODEE_CURATION_FETCH_MAX_PAGES` | Maximum pages in one Extended Curation run; default `20`, bounded to `1`–`100`. |
| `MELODEE_CURATION_FETCH_MAX_REDIRECTS` | Maximum manually revalidated redirect hops; default `5`, bounded to `0`–`20`. |
| `MELODEE_CURATION_FETCH_TIMEOUT_SECS` | Per-request timeout; default `20` seconds. |
| `MELODEE_CURATION_FETCH_RUN_TIMEOUT_SECS` | Per-run timeout; default `180` seconds. |
| `MELODEE_CURATION_FETCH_PER_ORIGIN_CONCURRENCY` | Per-origin request bound; default `2`. |
| `MELODEE_*_IMAGE` | Six immutable references matching `versions.lock.json`. No `latest`. |

## Inspect the effective configuration

Admin UI → System → Configuration is a read-only projection of the effective
process environment: non-secret values are shown, every secret is reported only
as configured or absent, and the response sets `restartRequired: true`.
Configuration remains environment-only, so edit `.env` or `config/api.env` and
restart the API to apply a change. The effective artwork source-image bound is
also advertised to clients as `maxArtworkBytes` by `GET /api/v1/capabilities`.
Admin UI → System → Doctor is the companion read-only health report; it runs
bounded checks and never mutates configuration.

`install` verifies the mounts before migrating: library and inbound must be
group-writable with the setgid bit (mode 2770) and owned by
`MELODEE_STORAGE_GID`. World-writable storage is refused. A container-identity
write probe (`storage-check`) runs as the API user with the same group, so a
permission failure is actionable before schema work. Ownership is never changed
automatically; fix the mount or `.env` instead of using `chmod 777`.

## Database deployment modes

Melodee supports two official database topologies. They use the same API image,
schema, forward-only migrations and application behavior; only database
ownership and lifecycle differ.

### Bundled mode (default)

An absent `MELODEE_DATABASE_MODE` means `bundled`, so existing installations
need no configuration change. The distribution runs PostgreSQL 17 as a Compose
service, initialises it from `config/postgres/init/`, and persists it in the
`postgres-data` volume. Its official-image bootstrap user (`POSTGRES_USER=melodee`)
is a cluster superuser used **only** for first-time initialisation, schema
migration and operator backup/restore. The long-running API connects as
`melodee_app`, a separate LOGIN role with no `SUPERUSER`, `CREATEDB`,
`CREATEROLE`, `REPLICATION` or `BYPASSRLS` attribute and no ownership of the
database or schema. It receives only `CONNECT`, `TEMPORARY`, schema `USAGE`,
table DML, sequence use and function execution. `config/postgres/init/` creates
the role on a fresh database; `scripts/system.py install` runs migrations with the
bootstrap credential in a one-shot container, and the API service never receives
that credential. `pg_trgm` is the only extension required by the migrations
(`0045_search_trigram_indexes.sql`); it is created by the operator migration step.

Changing the init script does not alter an existing database: PostgreSQL runs it
only when the data directory is empty. An existing installation adopts the
restricted model with:

```sh
python3 scripts/system.py db-credential-transition
```

The command verifies the database identity, generates an independent application
secret, updates the role attributes and grants, verifies over TCP that the role
cannot perform privileged operations, atomically rewrites only
`MELODEE_APP_DB_PASSWORD` in the private `.env`, and recreates the API container.
It never prints either secret and never deletes or recreates the database. If it
is interrupted, rerun it; it is idempotent. It is not used in external mode.

### External mode

External PostgreSQL is an officially supported, first-class topology. The
installation owner provisions and manages the server, the Melodee database, the
roles and the TLS material. Melodee connects to that database, owns only its
schema, migration ledger and application data, and never creates, starts, stops,
upgrades or deletes the server, its cluster, unrelated databases or roles.
Melodee also does not manage server-level backup, PITR, replication or tuning.

Select it explicitly, for example noninteractively:

```sh
python3 scripts/system.py configure --hostname music.example.test \
  --database-mode external \
  --db-admin-url 'postgresql://melodee_owner:CHANGE_ME@db.example.test:5432/melodee?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem' \
  --db-app-url   'postgresql://melodee_app:CHANGE_ME@db.example.test:5432/melodee?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem' \
  --db-client-image 'docker.io/library/postgres@sha256:<64-hex-digest>'
```

`configure` refuses to overwrite an existing `.env`; it never changes the
selected mode or rotates database credentials implicitly. Edit the private
`.env` deliberately to change a URL or rotate a secret. It also writes the
distribution's PostgreSQL image pin and the bundled placeholder credentials that
`compose.yaml` interpolates; those values are not sent to the external server and
the pinned image is a valid backup client when the server major matches. Both
URLs are literal:
no shell expansion, quoting or `$` interpolation. Percent-encode characters such
as `@`, `:`, `/` and `%` in usernames or passwords. DNS names, IPv4/IPv6
addresses, non-default ports, database names and PostgreSQL TLS query options are
supported. `MELODEE_DB_ADMIN_URL` and `MELODEE_DB_APP_URL` must name the same
database.

External mode is selected only by `MELODEE_DATABASE_MODE=external`. Missing
external URLs, an invalid URL, a bundled-mode configuration that also carries
external URLs, or a failed connection is an error: there is no implicit fallback
to bundled PostgreSQL and Melodee never creates a local database because an
external connection failed.

**Precedence and conflicts**

1. `MELODEE_DATABASE_MODE` is authoritative. Absent means `bundled`.
2. In `bundled` mode, non-empty `MELODEE_DB_*_URL` or `MELODEE_DB_CLIENT_IMAGE`
   values are rejected as conflicting configuration; they are not silently
   ignored.
3. In `external` mode, both URLs are required and must be valid.
4. The external admin URL is used only by one-shot migration/bootstrap/backup/
   restore operations. The long-running API receives only the app URL.
5. When `MELODEE_DB_CLIENT_IMAGE` is unset, external backup/restore falls back to
   the pinned bundled PostgreSQL image only if its major is compatible with the
   actual server. Preflight refuses an older client before a dump starts.

**Required external roles and permissions**

Create a dedicated database owner/migration role and a separate restricted
runtime role. Do not use a cluster superuser. Example for a DBA (run manually on
the external server; Melodee never executes these administrative statements):

```sql
CREATE ROLE melodee_owner LOGIN PASSWORD 'replace-with-a-strong-secret';
CREATE ROLE melodee_app LOGIN PASSWORD 'replace-with-another-strong-secret'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;

CREATE DATABASE melodee OWNER melodee_owner;
\connect melodee
GRANT CONNECT, TEMPORARY ON DATABASE melodee TO melodee_app;
GRANT USAGE ON SCHEMA public TO melodee_app;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
```

The migration role needs `CREATE` on the Melodee schema for its tables. If
`pg_trgm` is not already installed, it also needs `CREATE` on the database to
install the trusted extension (PostgreSQL 13+); otherwise a DBA may pre-create it
as an administrator:

```sql
CREATE EXTENSION IF NOT EXISTS pg_trgm;
```

Melodee's `install` applies the runtime DML/sequence/function grants to the app
role and records default privileges for future migrations. The app URL must not
use a superuser or a role with `CREATEDB`, `CREATEROLE`, `REPLICATION` or
`BYPASSRLS`; preflight rejects it. Recommended ownership: `melodee_owner` owns the
Melodee database and schema objects; `melodee_app` owns nothing and has only
runtime DML/schema usage. Backups can use a role with read access to the Melodee
database and schema; server-level backup/PITR remains the owner's responsibility.

**TLS**

PostgreSQL TLS is configured through the URL (`sslmode`, `sslrootcert`, and
optionally `sslcert`/`sslkey`). `sslmode=verify-full` with a private CA is
recommended. Put the CA PEM below `MELODEE_DB_TLS_CA_PATH` and reference it as
`/etc/melodee-db/<name>`; the directory is mounted read-only into the API,
schema-check and one-shot client containers. Melodee never disables certificate
verification automatically. A `sslrootcert` outside `/etc/melodee-db/` is
rejected because it cannot be mounted deterministically.

**Backup client compatibility**

`pg_dump`/`pg_restore` must be the same major as, or newer than, the server.
Set `MELODEE_DB_CLIENT_IMAGE` to an immutable official PostgreSQL client image
for the server major. Obtain a digest, for example:

```sh
docker pull postgres:18-bookworm
docker inspect --format '{{index .RepoDigests 0}}' postgres:18-bookworm
```

Bundled mode uses its pinned PostgreSQL image. External preflight and every
backup/restore check the actual server major and refuse an incompatible client.

## Named volumes

`api-data` persists independently of container replacement and exists in both
modes; it holds API state (identity, keys and protected objects) at
`/var/lib/melodee`. In bundled mode `postgres-data` also persists PostgreSQL data
at `/var/lib/postgresql/data`. External mode never creates or mounts
`postgres-data`; the database contents live on the owner-managed server and are
not a local volume. Neither volume is a substitute for backing up every
registered Storage Volume. See [backup and recovery](backup-restore.md).

Storage identity lives in `<mount>/.melodee-volume`. Do not delete, copy over or
recreate markers. Mount real NAS paths on the host first; `create_host_path:
false` refuses to create a missing bind directory, but a mounted filesystem that
disappears behind an existing directory needs an operator mount-identity check.

## Optional providers

Copy `config/api.env.example` to `config/api.env` (mode 0600) and uncomment only
the keys you need. The file is mounted as environment for the API service only;
`scripts/system.py` allowlists and validates every key and refuses core runtime
settings and the disposable test-credential variables. Malformed values fail
closed and error messages name the variable, never the secret value.

| Variable | Validation |
| --- | --- |
| `MELODEE_SMTP_HOST` | bare hostname |
| `MELODEE_SMTP_PORT` | TCP port 1–65535 |
| `MELODEE_SMTP_USERNAME`, `MELODEE_SMTP_PASSWORD` | non-empty literal, no newlines |
| `MELODEE_SMTP_FROM` | bare email address |
| `MELODEE_SMTP_TLS` | `starttls` (default), `tls` or `none` (controlled local only) |
| `MELODEE_GOOGLE_CLIENT_ID`, `MELODEE_GOOGLE_CLIENT_SECRET` | non-empty literal |
| `MELODEE_GOOGLE_REDIRECT_URI` | exact `http(s)` redirect URI |
| `MELODEE_AUTH_BROWSER_RETURN_URL` | must stay on `https://<MELODEE_HOSTNAME>` |
| `MELODEE_ARTWORK_PROVIDER_HOSTS` | optional 1–32 comma-separated bare hostnames; when set, restricts artwork URL fetching and provider adapters to those hosts (empty allows public HTTPS) |
| `MELODEE_ARTWORK_PROVIDERS` | ordered comma-separated `provider:mode` entries (including the optional `musicbrainz` identity resolver); providers are disabled unless configured |
| `MELODEE_ARTWORK_FANART_API_KEY`, `MELODEE_ARTWORK_THEAUDIODB_API_KEY`, `MELODEE_ARTWORK_BRAVE_API_KEY` | optional provider credentials; redacted in configuration output |
| `MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS`, `MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS`, `MELODEE_ARTWORK_BRAVE_COST_MICROS`, `MELODEE_ARTWORK_PROVIDER_MAX_SPEND_MICROS` | per-provider daily request cap (`MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS` defaults to `0` = unlimited; positive integer enforces a daily cap) and optional Brave paid-search request/spend caps (zero Brave allowance makes no paid calls) |
| `MELODEE_ARTWORK_MAX_CANDIDATES`, `MELODEE_ARTWORK_PROVIDER_TIMEOUT_SECS`, `MELODEE_ARTWORK_PROVIDER_CONCURRENCY` | bounded candidate downloads, request timeout and per-worker-process per-provider concurrency (1–32, default 1) |
| `MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_WIDTH`, `MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_HEIGHT`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT` | preferred dimensions used to rank provider candidates (defaults 1200×1200 Release, 1000×1000 Artist portrait) |
| `MELODEE_ARTWORK_LOCAL_MIN_WIDTH`, `MELODEE_ARTWORK_LOCAL_MIN_HEIGHT`, `MELODEE_ARTWORK_REMOTE_RELEASE_MIN_WIDTH`, `MELODEE_ARTWORK_REMOTE_RELEASE_MIN_HEIGHT`, `MELODEE_ARTWORK_REMOTE_RELEASE_ASPECT_PERCENT`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT`, `MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT`, `MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_WIDTH`, `MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_HEIGHT`, `MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_ASPECT_PERCENT` | per-origin/per-purpose minimum dimensions and maximum aspect percentages (defaults: local 300×300; Release/portrait 600×600 at 118/160%; logo 300×300 at 300%) |
| `MELODEE_ARTWORK_NIGHTLY_OWNERS`, `MELODEE_ARTWORK_NIGHTLY_MINUTE`, `MELODEE_ARTWORK_NIGHTLY_MAX_MINUTES` | bounded nightly admissions, server-local minute-of-day and per-run runtime cap |
| `MELODEE_ARTWORK_ARTIST_COALESCE_SECONDS` | delay before queued Artist portrait provider work becomes eligible (0–3600, default 0) |
| `MELODEE_WEBAUTHN_ALLOWED_AAGUIDS` | comma-separated 32-hex AAGUIDs (empty allows any authenticator) |
| `MELODEE_TELEGRAM_BOT_TOKEN` | Telegram bot-token shape |
| `MELODEE_TELEGRAM_CHAT_ID` | numeric chat id |
| `MELODEE_TELEGRAM_MIN_SEVERITY` | `info`, `warning` or `critical` |
| `MELODEE_TELEGRAM_EVENTS` | lowercase comma-separated event names |
| `MELODEE_TELEGRAM_MAX_PER_MINUTE` | 1–60 |
| `MELODEE_TELEGRAM_API_BASE` | `https` URL (default `https://api.telegram.org`) |

See [Artwork discovery and replacement](artwork-manager.md) for provider
configuration, limits, troubleshooting and rollback.

Artwork URL fetching accepts any public HTTPS image URL by default. Setting
`MELODEE_ARTWORK_PROVIDER_HOSTS` restricts it to the listed hosts; loopback HTTP
is accepted only for an explicitly allowlisted loopback test host.

Provider settings reach the running API container through the service
`env_file`; the qualification stack proves this with
`MELODEE_ARTWORK_PROVIDER_HOSTS` and `MELODEE_AUTH_BROWSER_RETURN_URL`. Enabling
Telegram or SMTP only configures delivery; it does not prove a listener or mail
server accepts the traffic, so run an enabled/disabled delivery smoke in your own
environment.

The API accepts secret-bearing environment variables rather than a file-secret
contract. Root, Docker administrators and backups can read them. Protect the
Docker socket, host and recovery points; a future release should support a real
secret source.

## TLS

Place a certificate chain and key in `MELODEE_TLS_PATH`. The edge serves HTTPS on
443 and binds loopback by default. For LAN access set `MELODEE_BIND_IP` to a
specific LAN/VPN address and apply a host firewall; public exposure requires the
separate security review. Certificate replacement and renewal are described in
[operations](operations.md).

### Reverse-proxy front mode (ADR-0046)

When an operator runs their own TLS-terminating reverse proxy (for example
Caddy) in front of the service, the bundled edge can instead serve plain HTTP
behind it: set `MELODEE_EDGE_MODE=proxy-front` and, optionally,
`MELODEE_EDGE_PORT` (default 5000). The edge then listens on internal port
8080 without TLS and publishes on that port; the front proxy remains the only
public origin and keeps its `X-Forwarded-*`/streaming configuration. No TLS
material is required on the Melodee host in this mode. The plain listener must
never be published to untrusted networks. Absence of the mode key keeps the
bundled TLS edge.
