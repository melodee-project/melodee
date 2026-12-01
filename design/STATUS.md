# Status — starter 0.1.0-dev.0

**Outcome: starter repository prepared. No production/deployment qualification.**
The official repository exists and was empty when read on 2026-12-01. This ZIP is
an initial repository content package; no Git commit, push, tag, package change,
container pull, live deployment or real media operation was performed.

## Implemented starter scope

Repository structure, README, docs/design split, Compose service topology,
explicit image lock/status, secure local configuration helper, candidate gating,
CLI launcher, schema-check/initial migration orchestration, TLS proxy/Auth UI
adapter configuration, private DB-only backup helper, read-only smoke checks,
unit checks and CI scaffold, roadmap and operator runbooks.

## Open release blockers

| ID | Blocker | Acceptance |
| --- | --- | --- |
| D-01 | Component image publication/visibility, immutable pins and architecture | All six references verified; source labels, digests, licenses and platform inventory recorded. |
| D-02 | Admin UI container contract | Actual image serves `/admin/` + assets, expected headers and version metadata on internal HTTP port. |
| D-03 | Auth UI adapter, browser origin and handoff | Real browser login/bootstrap/passkey/CSRF and admin continuation verified end to end. |
| D-04 | CLI container credential model, trust and file I/O | Bundled CLI on both architectures; secure interactive store or explicitly approved supported model; scoped automation, TLS, import/export. |
| D-05 | Fresh Storage Volume registration and NAS identity | Documented supported initial registration/protected objects; wrong/missing mount fails closed; no raw SQL. |
| D-06 | Routing, resource limits and security | Full API/client route inventory; share limits, exact upload bounds, range/SSE, secrets/logs, browser headers, network isolation and independent security review. |
| D-07 | Cross-component contract/version compatibility | Runtime contract hashes and supported API versions reconciled; actual API 1.0.1 remediation changes qualified with all clients. |
| D-08 | Upgrade and recovery | Interrupted fresh install, previous-to-next migration and full isolated restore with coherent media/DB verified. |
| D-09 | Real media/client and platform qualification | Synthetic then owner-approved library/NAS, providers/DecentDB, actual Android/AA and desktop/compatibility clients, resource/soak checks on target platforms. |
| D-10 | Legacy transition and product identity | Old links/GHCR packages preserved, website/migration messaging coordinated, approved logo assets added. |
| D-11 | Release distribution and automation | Versioned downloadable bundle, checksums, release pipeline and required evidence, explicit owner approval. |

No blocker is closed merely by adding a document, unit test, candidate template
or setting a lock status. The starter's evidence report distinguishes static
checks from unavailable runtime tests. See `evidence/STARTER-VERIFICATION.md`.
