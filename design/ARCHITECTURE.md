# Distribution architecture

## Product boundary (agreed)

`melodee-project/melodee` is the official single-host distribution. API, Admin UI,
Auth UI and CLI retain independent repositories and release trains. PostgreSQL
is the Catalog datastore; no new business logic or duplicate domain models here.
Android/Android Auto and MeloAmp are independently installed. The CLI is bundled
and invoked on demand by `./melodee`; user-installed native CLI remains valid.

## Proposed implementation baseline

- Linux Docker Compose, immutable OCI image manifest pins, no builds/submodules.
- Edge nginx on a single operator-selected host HTTPS origin, loopback by default;
  TLS certificates supplied by the operator. No public access until reviewed.
- API on front and DB networks; database on internal network only. The edge is
  the only host-published port. UIs are internal HTTP static servers. Browser
  session and CSRF contracts remain API-owned; preserve browser request headers.
- Auth UI current documented image uses an nginx template with TLS at 8443 and
  root `/assets/`. The candidate mounts a static-only HTTP template in its place;
  it preserves the upstream security-header include. This is an explicit adapter
  to verify against actual images, not a new upstream guarantee.
- Admin UI needs an image serving `/admin/` and its assets on internal HTTP 8080;
  not currently verified or published. Do not invent an image's port or entrypoint.
- The CLI uses the public HTTPS origin with a Docker DNS alias. Its workspace is
  the only host bind. The ordinary container may not support upstream encrypted
  credentials. Do not relax TLS or credential requirements to make it pass.
- Named volumes for DB and API private state; stable bind paths for inbound and
  library; no binary blobs in the Catalog DB. Additional volumes require actual
  mount and identity verification, not guessed storage configuration.
- DecentDB reference data is an artifact; no daemon included without API contract
  evidence. SMTP/provider services external; Telegram configuration is planned.

## Startup semantics

First install explicitly applies migrations against an empty database, then runs
an immutable schema check before API startup. Proxy starts after services start,
not after API readiness (the storage-registration/bootstrap sequence may require
initial access). Liveness and readiness must remain distinct. A failed schema
check blocks API startup. The bootstrap secret is a separate private local
operator action, never an automatically logged setup step. Fresh registration
of the first Storage Volume before a durable passkey is established is an open
integration task; solve with supported API/operator contracts, not raw SQL.

## Request routing

| Route | Destination |
| --- | --- |
| `/` | Redirect to `/admin/` |
| `/admin/…` | Admin UI, unchanged path |
| `/auth/…`, `/assets/…`, `/version.json` | Auth UI, unchanged path (root asset base is current upstream design) |
| `/api/…`, `/healthz`, `/readyz` | API; API routes never enter SPA fallback |
| `/rest`, `/System`, `/Users`, `/Items`, `/Audio`, `/Sessions`, `/Playlists` prefixes | Initial compatibility inventory from upstream Auth UI; verify complete API routes |
| Other routes | 404 |

No path rewriting or CORS workaround. The edge rate-limits public-share routes;
streaming and SSE disable proxy buffering. Review exact route inventory, upload
limits, auth handoff, cookie/security headers, redirects, errors and credentials
in paths/queries. Current default body limit is 1 MiB pending a precise validated
artwork/upload route limit. Access logging is off at edge/Auth adapter. API/admin
logs, crash dumps and other possible leaks still require security review.

## Future options, not current claims

External PostgreSQL and external TLS proxy, additional Storage Volumes, Portainer,
Unraid/TrueNAS instructions and possibly Helm can be separate tested deployment
profiles. A Compose override for a second volume would add a read/write bind at a
stable `/media/volume-two`, with `create_host_path: false` and API registration;
no override is loaded by the starter helpers. Do not add Kubernetes or platform
specific code before single-host qualification. Consider an operator-owned private
CA trust and credential-store strategy with component maintainers.
