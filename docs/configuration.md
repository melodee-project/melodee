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
| `MELODEE_DB_PASSWORD` | Generated 64-hex bootstrap/administrative secret; used only by PostgreSQL initialisation, the one-shot migration step and operator backup/restore. Never given to the long-running API. |
| `MELODEE_APP_DB_PASSWORD` | Independently generated 64-hex secret for the restricted `melodee_app` runtime role. Configuration is refused if it equals the bootstrap secret. |
| `MELODEE_STORAGE_GID` | Numeric host group the non-root API joins to write storage. Defaults to the operator's primary gid; set it to the NAS/mount group. |
| `MELODEE_LIBRARY_PATH` | Host path mounted at `/media/library`. |
| `MELODEE_INBOUND_PATH` | Host path mounted at `/media/library/inbound` (inside the library mount). |
| `MELODEE_TLS_PATH` | Host directory with `fullchain.pem` and `privkey.pem`; read-only in the edge. |
| `MELODEE_CLI_PATH` | Private host workspace mounted at `/workspace` only for the CLI. |
| `MELODEE_CA_FILE` / `MELODEE_CA_BUNDLE` | Optional host-only launcher input: absolute path to a read-only PEM certificate bundle for a private CA. Not stored in `.env`; see [CLI](cli.md). |
| `MELODEE_*_IMAGE` | Six immutable references matching `versions.lock.json`. No `latest`. |

`install` verifies the mounts before migrating: library and inbound must be
group-writable with the setgid bit (mode 2770) and owned by
`MELODEE_STORAGE_GID`. World-writable storage is refused. A container-identity
write probe (`storage-check`) runs as the API user with the same group, so a
permission failure is actionable before schema work. Ownership is never changed
automatically; fix the mount or `.env` instead of using `chmod 777`.

## Database profile

The supported profile is the bundled PostgreSQL 17 container. Its official-image
bootstrap user (`POSTGRES_USER=melodee`) is a cluster superuser used **only** for
first-time initialisation, schema migration and operator backup/restore. The
long-running API connects as `melodee_app`, a separate LOGIN role with no
`SUPERUSER`, `CREATEDB`, `CREATEROLE`, `REPLICATION` or `BYPASSRLS` attribute and
no ownership of the database or schema. It receives only `CONNECT`, `TEMPORARY`,
schema `USAGE`, table DML, sequence use and function execution. `config/postgres/init/`
creates the role on a fresh database; `scripts/system.py install` runs migrations
with the bootstrap credential in a one-shot container, and the API service never
receives that credential. `pg_trgm` is the only extension required by the
migrations (`0045_search_trigram_indexes.sql`); it is created by the operator
migration step.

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
is interrupted, rerun it; it is idempotent.

An external or managed PostgreSQL service is **not supported** by 1.0.0. If you
operate one anyway, it must pre-create `pg_trgm`, a migration credential with
schema authority and a restricted runtime role matching the grants above; no
preflight covers that unsupported profile.

## Named volumes

`postgres-data` and `api-data` persist independently of container replacement.
PostgreSQL data lives at `/var/lib/postgresql/data`; API state (identity, keys and
protected objects) at `/var/lib/melodee`. These are not substitutes for backing
up every registered Storage Volume. See [backup and recovery](backup-restore.md).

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
| `MELODEE_ARTWORK_PROVIDER_HOSTS` | 1–32 comma-separated bare hostnames; empty disables provider artwork |
| `MELODEE_WEBAUTHN_ALLOWED_AAGUIDS` | comma-separated 32-hex AAGUIDs (empty allows any authenticator) |
| `MELODEE_TELEGRAM_BOT_TOKEN` | Telegram bot-token shape |
| `MELODEE_TELEGRAM_CHAT_ID` | numeric chat id |
| `MELODEE_TELEGRAM_MIN_SEVERITY` | `info`, `warning` or `critical` |
| `MELODEE_TELEGRAM_EVENTS` | lowercase comma-separated event names |
| `MELODEE_TELEGRAM_MAX_PER_MINUTE` | 1–60 |
| `MELODEE_TELEGRAM_API_BASE` | `https` URL (default `https://api.telegram.org`) |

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
