# Roadmap and acceptance register

## D0 — consolidated 1.0.0 source baseline (done)

Consolidate the four component repositories into this repository, reset history to
one initial commit, tag `v1.0.0`, preserve component versions and the
authoritative contract, and make every development, CI and website input
repository-local. No production claims.

## D1 — component publication and runtime contracts

- Read the committed component sources in this repository and exact release
  metadata; do not work from stale source versions. Confirm API remediation
  release and image rights.
- Complete packaging in the component directories where missing (especially CLI
  and Admin UI). Verify the Auth UI internal listener adapter or replace it with a
  supported contract. Select PostgreSQL and edge versions/digests.
- Build a runtime contract table including version, digest, platforms, ports,
  entrypoint, health semantics, assets, supported env, mounts, UID/GID and licenses.
- The candidate lock is populated with actual immutable published references:
  all six images are pinned by multi-arch index digest, and the four first-party
  images are published to GHCR. Remaining D1 work is qualification, not
  publication: pull and inspect the pinned images for amd64/arm64, verify the
  runtime contracts and component version metadata together, and close the open
  integration items. Acceptance: the pinned candidate images pass that runtime
  contract verification.

## D2 — disposable single-host integration

- Build a unique ephemeral project, synthetic media, private CA and isolated DB.
- Qualify first-install, schema check, volume registration, bootstrap and durable
  sign-in path, interrupted install recovery and repeated starts.
- Verify browser Auth UI and Admin UI real flows, recent-auth, CSRF, secure cookies,
  exact origin, assets, SPA/API path precedence, provider disabled/error states.
- Verify bundled CLI help, version, doctor, automation and interactive credentials,
  workspace files, no privileged mounts, TLS trust and exit codes.
- Exercise ingest, normalization, duplicates, search, canonical favorites, playlists,
  playback ranges, reports, jobs, operations and supported compatibility clients.
- Verify share rate limits, upload body bounds, SSE, missing NAS, restart, volume
  persistence, concurrent jobs and network isolation. Use actual upstream contract.
  Acceptance: repeatable automated system tests with explicit failures/gaps. The
  candidate edge now has a synthetic-upstream routing test plus reproducible
  nginx/Markdown/Compose checks; real component-image integration remains open.

## D3 — lifecycle, security, performance

- Define and qualify full backup/restore, upgrade/resume and rollback with test
  data. Only then implement safe upgrade/restore tools; prove no destructive
  automatic migration on a live old version.
- Validate provenance/licensing, supply chain, secret handling, log hygiene,
  permissions, TLS renewal and proxy hardening; independent security review.
- Benchmark actual hardware and library scales, resource bounds, soak, multi-arch
  testing and real NAS semantics. Real media/provider credentials require explicit
  owner authorization. Document measured sizing and limitations.

## D4 — product release

- Qualify owner-selected real clients (Android/AA independently installed,
  MeloAmp, OpenSubsonic/Jellyfin players) without shipping them in Compose.
- Coordinate legacy link/package migration, migration docs and approved branding.
- Publish signed/checksummed release bundle only after explicit approval and all
  required gates. Make the public README reflect actual support and capabilities.

## D5 — expansion (not first-release requirements)

External PostgreSQL is supported under [ADR-0044](ADR/0044-external-postgresql.md)
and is no longer an expansion item. Existing reverse proxies, extra storage
volumes, Portainer, Unraid/TrueNAS, automatic TLS and advanced infrastructure
remain expansion work after the default stack is stable. Evaluate Kubernetes/Helm
only on real user demand.
