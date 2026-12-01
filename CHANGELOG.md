# Changelog

## 0.1.0-dev.1 — distribution hardening

- Split lifecycle diagnostics from the qualification gate: `status`, `stop`,
  `smoke` and `db-backup` no longer require a qualified lock, pins, TLS files or
  readable storage.
- Add `install --resume`, label-based project resource detection and a warning
  when another Compose project owns a Melodee database volume.
- Add reproducible static checks (Markdown links, real `nginx -t` for both
  templates) and a real-nginx edge routing test with synthetic upstreams.
- Harden the edge: streaming-only buffering include, vendored Auth UI security
  headers, provisional 16 MiB `/api/` request bound, gzip, `init: true`, a
  `curl`/`wget` API healthcheck fallback and a least-privilege `schema-check`.
- Add safety, lock, drift, install, stop and route-table tests; add ruff and
  shellcheck configuration and a Python 3.11/3.13 CI matrix with nginx.
- Add licensing scope notice, logo in the README, graphics provenance notes and
  refreshed status/evidence records. No image was published or qualified.
- Website: remediate all npm advisories to zero with three documented transitive
  overrides, commit the Playwright browser gate, add `npm run prechecks`
  (audit, licensing, secrets, lock integrity, builds, links, browser/visual),
  harden the Pages workflow and add Dependabot grouping.

## 0.1.0-dev.0 — initial development starter

- Establish the official multi-component Melodee distribution repository.
- Add pinned-image lock scaffold, Compose topology, candidate TLS routing and
  bundled CLI launcher, private local configuration, installation/schema guard,
  database-only backup and smoke helpers.
- Add operator documentation, design records, release gates and starter checks.
- No container images published or system deployment qualified. See status.
