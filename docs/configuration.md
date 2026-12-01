# Configuration and storage

The root `.env` is Compose interpolation input, generated privately (0600) by
`configure`. Do not commit it or paste rendered Compose config into issue reports.
The helper accepts literal values without quoting, whitespace, expansion or shell
syntax; it does not source `.env`. Paths are absolute or repository-relative,
without spaces or parent traversal. The starter intentionally limits IPv4 and a
single HTTPS hostname/port; advanced proxy topologies are future work.

| Key | Meaning |
| --- | --- |
| `COMPOSE_PROJECT_NAME` | Local Compose resource namespace; default `melodee`. Never change it to recover missing data. |
| `MELODEE_HOSTNAME` | Lowercase DNS hostname; used for origin, TLS, WebAuthn and CLI network alias. |
| `MELODEE_BIND_IP` | Host interface for HTTPS; default `127.0.0.1`. |
| `MELODEE_DB_PASSWORD` | Generated 64-character lowercase hex secret; URL-safe for the API database URL. |
| `MELODEE_LIBRARY_PATH` | Host path mounted at `/media/library`. |
| `MELODEE_INBOUND_PATH` | Host path mounted at `/media/inbound`. |
| `MELODEE_TLS_PATH` | Host path containing fullchain and key; read-only in proxy. |
| `MELODEE_CLI_PATH` | Private host workspace mounted at `/workspace` only for the CLI. |
| `MELODEE_*_IMAGE` | Six immutable references matching `versions.lock.json`. No `latest`. |

Named volumes `postgres-data` and `api-data` persist independently of container
replacement. PostgreSQL's data directory is `/var/lib/postgresql/data` for the
proposed PostgreSQL 17 image; API state uses `/var/lib/melodee`. These are not
substitutes for backing up every registered Storage Volume and protected object.
The API owns storage identity, marker files and registration; do not delete or
recreate markers. Mount real NAS paths on the host first, verify mount identity
and fail closed if absent. `create_host_path: false` prevents Docker creating
missing bind directories; it does not detect a mounted filesystem disappearing
behind an existing mountpoint. A host mount-identity guard is still required.

The API runs non-root. Verify the actual published image UID/GID and grant only
necessary directory permissions; do not run `chmod -R 777` or blindly chown a
music collection. Keep inbound and library separate, and preserve stable container
paths across upgrades. Additional Storage Volumes need a reviewed Compose
extension and API registration. An example is described in `design/ARCHITECTURE.md`;
no external PostgreSQL or arbitrary override is supported by this starter helper.

## Optional providers

Copy `config/api.env.example` to `config/api.env`, mode 0600, and set only the
provider keys required. Exact SMTP and Google settings are in the API repo.
Google identity linking additionally depends on the Auth UI image's public build
configuration. Do not assume setting an API variable enables all browser flows.
The helper allowlists provider variables and rejects test-credential or core
runtime overrides. SMTP should use TLS; no insecure SMTP profile is recommended.
Telegram and DecentDB configuration remain integration work; no additional daemon
is assumed for the reference-data artifact.

The current upstream API accepts secret-bearing environment variables rather
than a file-secret contract. These are visible to root and Docker administrators;
protect access to the Docker socket, host and backups. Future work should support
real secret sources without making plaintext credentials available to browsers.
