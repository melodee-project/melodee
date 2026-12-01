# Component contracts and source observations

Observed through read-only GitHub repository access on 2026-12-01. These are
source-tree observations, **not proof of container publication or ABI/runtime
compatibility**. Main branches are mutable. During actual qualification, capture
exact tagged commit, manifest digest, image labels, OCI architecture and the
matching contract artifacts. The current source-version hints are recorded in
`versions.lock.json` with null image pins.

| Component | Source observation | Distribution obligation |
| --- | --- | --- |
| API 1.0.1 | Dockerfile uses non-root `melodee`, entrypoint `melodee-api`, command `serve`, HTTP 8080, `/readyz`; migration/bootstrap commands. Source docs identify 1.0.1 remediation candidate, not published. | Pin actual image; verify `--version`, migration, storage, healthcheck tool (`curl`/`wget`) and contract hash. Capture its trusted-proxy client-IP setting. Confirm `migrate`/schema check needs no media mounts. Resolve publication licensing. |
| Admin UI 2026.11.0-rc.0 | Docs describe React static output `/admin/` and same-origin API/Auth UI. No root Dockerfile verified. | Publish verified OCI image; confirm HTTP port, routes, runtime security headers and cache behavior. Proposed internal port 8080. |
| Auth UI 2026.11.0-rc.0 | Dockerfile nginx static image, port 8443/TLS by default, `MELODEE_UI_PORT` template, security-header include. Vite default root assets. | Publish image; verify explicit adapter mount path, template/static paths and internal HTTP serving with browser security intact. This distribution vendors its own security-header include. |
| CLI 2026.11.0-rc.1 | README native command `melodee`, `--server`, private token-file support, Linux `systemd-creds` 256+ interactive store. No root Dockerfile verified. | Publish multi-arch image; qualify entrypoint, UID/GID, workspace, TLS and credential store. |
| PostgreSQL 17 | Upstream API `docker-compose.yml` uses `postgres:17-alpine` named data volume. | Select supported immutable multi-arch digest; verify permissions, upgrade and restore tooling. |
| nginx 1.29 | Current Auth UI image uses nginx 1.29 Alpine. Separate edge is a distribution design choice. | Select supported immutable multi-arch digest; validate template substitution, TLS and routing. |

## Source links

- [API deployment](https://github.com/melodee-project/melodee-api/blob/main/docs/deployment.md)
- [API bootstrap](https://github.com/melodee-project/melodee-api/blob/main/docs/bootstrap.md)
- [API browser sessions](https://github.com/melodee-project/melodee-api/blob/main/docs/browser-sessions.md)
- [API Dockerfile](https://github.com/melodee-project/melodee-api/blob/main/Dockerfile)
- [API Compose](https://github.com/melodee-project/melodee-api/blob/main/docker-compose.yml)
- [Admin deployment](https://github.com/melodee-project/melodee-admin-ui/blob/main/docs/deployment.md)
- [Auth Dockerfile](https://github.com/melodee-project/melodee-auth-ui/blob/main/Dockerfile)
- [Auth nginx template](https://github.com/melodee-project/melodee-auth-ui/blob/main/deploy/nginx/default.conf.template)
- [CLI configuration and security](https://github.com/melodee-project/melodee-cli/blob/main/docs/configuration.md)

## Required cross-component interface agreement

Use actual API OpenAPI artifact SHA, runtime version/metadata, auth UI/API
supported version range and Admin/CLI exact pins; a version number alone does
not establish compatibility. The Admin UI deployment docs record missing upstream
Auth UI post-sign-in continuation to `/admin/…`; qualify the handoff and stale
session/step-up flows together. No component should obtain broad credentials
from Compose. Upstream API deployment docs require additional proxy authentication
for public internet administration; the initial LAN/VPN-only design does not
implement a public remote-admin proxy authentication layer.

- The edge overwrites `X-Forwarded-For` with the direct client address. The API's
  trusted-proxy/client-IP configuration must be captured from its actual contract
  and verified; do not infer it from a header name.
- Request-body bounds are a distribution policy: 1 MiB by default and a provisional
  16 MiB on `/api/`, pending exact upload/artwork limits.

## Explicitly unresolved

Exact fresh Storage Volume registration, NAS mount guards, complete route and
upload inventory, trusted-proxy client-IP behavior, provider and DecentDB artifact
configuration, private CA trust in CLI, full interactive CLI credential support,
cross-component version metadata, full production TLS renewal and public access
hardening. These are recorded as
release blockers in `STATUS.md`; do not add undocumented settings or direct SQL.
