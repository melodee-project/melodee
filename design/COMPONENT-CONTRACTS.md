# Component contracts and source observations

Observed from the consolidated repository's component sources (`api/`,
`admin-ui/`, `auth-ui/`, `cli/`); these files were previously separate
repositories and now share one Git history. The current `versions.lock.json`
status is `candidate`: all six image references are pinned by multi-arch index
digest and published (the four first-party images on GHCR), and the contract is
`1.7.0` (SHA-256
`f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`,
234 paths / 287 operations / 126 administrative operations / 363 schemas).
Pinning and publication are **not proof of ABI/runtime compatibility or
production qualification**. During qualification, capture the exact tag, source
revision, manifest digest, image labels, OCI architecture and the matching
contract artifacts.

| Component | Source observation | Distribution obligation |
| --- | --- | --- |
| API 1.7.0 | Dockerfile uses non-root `melodee`, entrypoint `melodee-api`, command `serve`, HTTP 8080, `/readyz`; migration/bootstrap commands. Published as `ghcr.io/melodee-project/melodee-api:1.7.0` and pinned by multi-arch index digest; not production-qualified. | Qualify the pinned image: verify `--version`, migration, storage, healthcheck tool (`curl`/`wget`) and contract hash. Capture its trusted-proxy client-IP setting. Confirm `migrate`/schema check needs no media mounts. Resolve publication licensing. |
| Admin UI 2026.12.2 | React static output at `/admin/` behind the same-origin API/Auth UI; `admin-ui/Dockerfile` builds the published image. Pinned by digest on GHCR; not production-qualified. | Qualify the pinned image: confirm HTTP port, routes, runtime security headers, cache behavior and the authenticated shell boundary. |
| Auth UI 2026.12.0 | Dockerfile nginx static image, port 8443/TLS by default, `MELODEE_UI_PORT` template, security-header include. Published on GHCR and pinned by digest; not production-qualified. | Qualify the pinned image: verify explicit adapter mount path, template/static paths and internal HTTP serving with browser security intact. This distribution vendors its own security-header include. |
| CLI 2026.12.2 | Native command `melodee`, `--server`, private token-file support, Linux `systemd-creds` 256+ interactive store; `cli/Dockerfile` builds the published image. Pinned by digest on GHCR; not production-qualified. | Qualify the pinned multi-arch image: entrypoint, UID/GID, workspace, TLS and credential store. |
| PostgreSQL 17 | Docker official image pinned by multi-arch index digest in `versions.lock.json`; bundled profile with a named data volume. | Qualify the pinned image: permissions, upgrade and restore tooling. |
| External PostgreSQL | Owner-managed PostgreSQL 15+ server; 17 and 18 are qualified external majors. The API already accepts an arbitrary `MELODEE_DATABASE_URL`. | Validate real credentials/permissions/extensions with `db preflight`; keep migration/runtime roles separate; use a matching one-shot client image for dump/restore; never provision or manage the external server. |
| nginx 1.29 | Docker official image pinned by multi-arch index digest; serves as the distribution edge. | Qualify the pinned image: template substitution, TLS and routing. |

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
- Request-body bounds are a distribution policy: 1 MiB by default and the
  configured `MELODEE_ARTWORK_MAX_BYTES` (default 50 MiB) on `/api/`; the API's
  per-route limits remain authoritative.

## Explicitly unresolved

Exact fresh Storage Volume registration, NAS mount guards, complete route and
upload inventory, trusted-proxy client-IP behavior, provider and DecentDB artifact
configuration, private CA trust in CLI, full interactive CLI credential support,
cross-component version metadata, full production TLS renewal and public access
hardening. These are recorded as
release blockers in `STATUS.md`; do not add undocumented settings or direct SQL.
