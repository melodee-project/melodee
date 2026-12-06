# Component contracts and source observations

Observed from the consolidated repository's component sources (`api/`,
`admin-ui/`, `auth-ui/`, `cli/`); these files were previously separate
repositories and now share one Git history. These are source-tree observations,
**not proof of container publication or ABI/runtime compatibility**. During
actual qualification, capture the exact tag, source revision, manifest digest,
image labels, OCI architecture and the matching contract artifacts. The current source-version hints are recorded in
`versions.lock.json` with null image pins.

| Component | Source observation | Distribution obligation |
| --- | --- | --- |
| API 1.1.0 | Dockerfile uses non-root `melodee`, entrypoint `melodee-api`, command `serve`, HTTP 8080, `/readyz`; migration/bootstrap commands. Source docs identify 1.1.0 remediation candidate, not published. | Pin actual image; verify `--version`, migration, storage, healthcheck tool (`curl`/`wget`) and contract hash. Capture its trusted-proxy client-IP setting. Confirm `migrate`/schema check needs no media mounts. Resolve publication licensing. |
| Admin UI 2026.11.0-rc.0 | Docs describe React static output `/admin/` and same-origin API/Auth UI. No root Dockerfile verified. | Publish verified OCI image; confirm HTTP port, routes, runtime security headers and cache behavior. Proposed internal port 8080. |
| Auth UI 2026.11.0-rc.0 | Dockerfile nginx static image, port 8443/TLS by default, `MELODEE_UI_PORT` template, security-header include. Vite default root assets. | Publish image; verify explicit adapter mount path, template/static paths and internal HTTP serving with browser security intact. This distribution vendors its own security-header include. |
| CLI 2026.11.0-rc.1 | README native command `melodee`, `--server`, private token-file support, Linux `systemd-creds` 256+ interactive store. No root Dockerfile verified. | Publish multi-arch image; qualify entrypoint, UID/GID, workspace, TLS and credential store. |
| PostgreSQL 17 | Upstream API `docker-compose.yml` uses `postgres:17-alpine` named data volume. | Select supported immutable multi-arch digest; verify permissions, upgrade and restore tooling. |
| External PostgreSQL | Owner-managed PostgreSQL 15+ server; 17 and 18 are qualified external majors. The API already accepts an arbitrary `MELODEE_DATABASE_URL`. | Validate real credentials/permissions/extensions with `db preflight`; keep migration/runtime roles separate; use a matching one-shot client image for dump/restore; never provision or manage the external server. |
| nginx 1.29 | Current Auth UI image uses nginx 1.29 Alpine. Separate edge is a distribution design choice. | Select supported immutable multi-arch digest; validate template substitution, TLS and routing. |

## Source links

All component sources are in this repository:

- [API deployment](../api/docs/deployment.md)
- [API bootstrap](../api/docs/bootstrap.md)
- [API browser sessions](../api/docs/browser-sessions.md)
- [API Dockerfile](../api/Dockerfile)
- [API Compose](../api/docker-compose.yml)
- [Admin deployment](../admin-ui/docs/deployment.md)
- [Auth Dockerfile](../auth-ui/Dockerfile)
- [Auth nginx template](../auth-ui/deploy/nginx/default.conf.template)
- [CLI configuration and security](../cli/docs/configuration.md)

## Required cross-component interface agreement

Use actual API OpenAPI artifact SHA, runtime version/metadata, auth UI/API
supported version range and Admin/CLI exact pins; a version number alone does
not establish compatibility. The Admin UI now enforces one application-level
boundary: the administration shell renders only after the API confirms the
session and an administrative capability. Anonymous and expired sessions are
replaced by the Auth UI with a validated same-origin `/admin/…` continuation;
authenticated non-administrators get a standalone Access Denied page; API
failure gets a standalone retry page. The Auth UI independently allowlists the
same administration route families, preserves functional query state, strips
tracking parameters and follows cross-application continuations with a document
navigation. Qualify this handoff, stale-session and step-up flows together. No
component should obtain broad credentials from Compose. Upstream API deployment docs require additional proxy authentication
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
