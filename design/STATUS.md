# Status — 0.1.0-dev.1

**Outcome: hardened starter. No component publication or deployment qualification.**
No Melodee component image has been pulled, published, tagged or run for this revision. No
real media, NAS, credentials or production data was accessed. This revision makes
the previously hand-recorded checks repeatable and fixes lifecycle, edge and test
gaps. It does **not** establish image availability, runtime contract compatibility
or a supported installation.

## Implemented in this revision

- Lifecycle commands split from the qualification gate: `status`, `stop`, `smoke`
  and `db-backup` read only local configuration, so a broken lock, missing TLS
  material or unreadable storage cannot prevent diagnosis or shutdown.
- `install --resume` and label-based project detection. Existing containers,
  volumes or networks are never adopted silently; a database volume owned by a
  different Compose project produces an explicit warning instead of a silent
  empty install.
- Repeatable edge verification: `scripts/do-static-extras.py` checks Markdown
  links and renders both nginx templates through a real `nginx -t`, and
  `tests/test_edge_routing.py` runs the candidate edge against synthetic
  upstreams (route precedence, redirects, 404 catch-all, host rejection,
  forwarded client address, public-share rate limit).
- CI now lints (ruff and shellcheck), installs nginx, and runs the gate on Python
  3.11 and 3.13 with a required Compose render.
- Edge hardening: buffering is disabled only on streaming/SSE routes through a
  separate include; Auth UI security headers are vendored in this repository
  instead of being loaded from an unverified image path; the API gets a
  provisional 16 MiB request bound while other routes keep 1 MiB; gzip for
  static assets; `init: true` on long-running services.
- `schema-check` no longer receives library/inbound media mounts or the front network; the API
  healthcheck accepts either `curl` or `wget` (still must be verified against
  the published image).
- New tests cover lock rejection, storage-path safety, provider-file allowlist,
  `.env`/Compose drift, install resume, label-based stop and the route table.
- The documentation website under `website/` was independently gated: npm audit
  0/0/0/0 with documented transitive overrides, clean `npm ci`, local/Pages-preview
  builds, link/anchor and Chromium browser checks. Canonical cutover remains
  blocked by the unreviewed legacy archive. See
  `design/evidence/website/remediation.md`.

## What the gates actually prove

The local gate proves source-level behavior: validation, Compose interpolation,
nginx configuration syntax, and routing between synthetic upstreams. It does
**not** prove that any published image has the expected entrypoint, ports,
assets, health tooling, UID/GID, migration behavior or security headers. It does
not prove browser authentication, CSRF, WebAuthn, queue/ingest behavior, backup
or restore, or multi-architecture support.

## What can be done without published images

Static validation, edge routing, lock/pin validation, lifecycle tooling, tests,
documentation and contract bookkeeping. Do not invent component image references,
digests, ports or runtime contracts to make a gate pass. D1 publication and the
real-stack half of D2 remain external blockers.

## Open release blockers

| ID | Blocker | Acceptance |
| --- | --- | --- |
| D-01 | Component image publication/visibility, immutable pins and architecture | All six references verified; source labels, digests, licenses, platform inventory and healthcheck tool (`curl`/`wget`) recorded. |
| D-02 | Admin UI container contract | Actual image serves `/admin/` + assets, expected headers and version metadata on internal HTTP port. |
| D-03 | Auth UI adapter, browser origin and handoff | Real browser login/bootstrap/passkey/CSRF and admin continuation verified end to end. The vendored security-header include removes the image-path dependency; the image's template/static behavior is still unverified. |
| D-04 | CLI container credential model, trust and file I/O | Bundled CLI on both architectures; secure interactive store or explicitly approved supported model; scoped automation, TLS, import/export. |
| D-05 | Fresh Storage Volume registration and NAS identity | Documented supported initial registration/protected objects; wrong/missing mount fails closed; no raw SQL. |
| D-06 | Routing, resource limits and security | Full API/client route inventory (including `/emby/` and other client top-level routes); trusted-proxy/client-IP contract; exact upload bounds (current edge caps: 1 MiB default, 16 MiB provisional on `/api/`); range/SSE, secrets/logs, browser headers, network isolation and independent security review. |
| D-07 | Cross-component contract/version compatibility | Runtime contract hashes and supported API versions reconciled; actual API 1.0.1 remediation changes qualified with all clients. |
| D-08 | Upgrade and recovery | Interrupted fresh install, previous-to-next migration and full isolated restore with coherent media/DB verified. `install --resume` exists but its interrupted-install semantics are unqualified. |
| D-09 | Real media/client and platform qualification | Synthetic then owner-approved library/NAS, providers/DecentDB, actual Android/AA and desktop/compatibility clients, resource/soak checks on target platforms. |
| D-10 | Legacy transition and product identity | Old links/GHCR packages preserved, website/migration messaging coordinated, approved logo assets with recorded provenance/license. Assets are committed; provenance/license are still open. |
| D-11 | Release distribution and automation | Versioned downloadable bundle, checksums, release pipeline and required evidence, explicit owner approval. |

No blocker is closed merely by adding a document, unit test, candidate template
or setting a lock status. The gate distinguishes static checks from unavailable
runtime tests. See
[`evidence/2026-12-01-hardening.md`](evidence/2026-12-01-hardening.md) and the
historical [`evidence/STARTER-VERIFICATION.md`](evidence/STARTER-VERIFICATION.md).
