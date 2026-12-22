<p align="center"><img src="graphics/logo/png/melodee-circular-badge-256.png" width="120" alt="Melodee logo"></p>

# Melodee

**A self-hosted music management and streaming system.**

This is the official source repository for the new Melodee architecture: the four
application components, the distribution, the documentation and the website in one
place. Install one product, not four source repositories. The distribution supplies
a single-host Docker Compose deployment, configuration, administration tools,
documentation and system qualification.

> **Current distribution: 1.17.0.**
> `1.17.0` is the current product and contract version, a MINOR additive release
> over the published `1.16.0` contract (tag `v1.16.0`): purpose-aware artwork
> discovery and replacement with durable searches, provider adapters, review-only
> alternatives and independent local ART-09 recovery (ADR-0100), plus a
> configurable per-server maximum artwork source-image size (ADR-0101). It also
> corrects artwork cache revalidation and ambiguous legacy-sidecar decoding.
> `versions.lock.json` pins all six images by immutable digest; the 1.17.0
> component images are pending publication for this release and the lock-update
> follow-up replaces the previous 1.16.0 image digests with registry-confirmed
> 1.17.0 digests. Manifest status remains `candidate` (not
> production-qualified). See [status](design/STATUS.md) and
> [qualification evidence](design/evidence/qualification/) for the qualification
> state. The established C# implementation remains at
> [melodee-net](https://github.com/melodee-project/melodee-net).
> Do not use this repository to upgrade a legacy database or media library in place.

## The product

Melodee's Canonical Music Architecture manages Artists, Releases and Tracks,
normalizes and ingests audio, maintains canonical listener state, and exposes
music through native APIs and compatible players. These are component objectives;
the distribution makes no claim of system-level feature parity or qualification yet.

## Administration surface

The Admin UI covers day-to-day operations: one-way Artist merge with explicit
Release mapping and a saved report, review-queue cleanup with queue-wide reason
counts and bulk deletion, Releases-without-artwork and Artists-without-artwork
reports, read-only inbound review/ingest diagnostics with row-level open-review
badges and a reason/watch-state dialog, server-sorted Release and Artist views
with the Artist Overview Releases grid and missing-artwork filter, durable
artwork search/provider/lock controls and revision restore, artwork uploads from
WebP or any public HTTPS image URL, Release alias management and complete search
totals, a read-only File Inspector for sidecar metadata, a read-only System
Doctor, a read-only
effective Configuration view (secrets are shown only as configured or absent,
and changes need a restart), and the in-app notification bell for security and
operations events.

| Component | Versioning | Responsibility | Docs |
| --- | --- | --- | --- |
| [`api/`](api/) | SemVer | Catalog, ingestion, streaming, jobs, authentication and the authoritative OpenAPI contract | [API docs](api/docs/) |
| [`admin-ui/`](admin-ui/) | CalVer | Operations and administration | [Admin UI docs](admin-ui/docs/) |
| [`auth-ui/`](auth-ui/) | CalVer | Browser login, bootstrap, authorization and recovery | [Auth UI docs](auth-ui/docs/) |
| [`cli/`](cli/) | CalVer | Bundled, on-demand command-line interface | [CLI docs](cli/docs/) |
| PostgreSQL | Persistent Catalog and operational state |
| nginx | Single HTTPS entry point and routing |

Android / Android Auto, MeloAmp and third-party players are installed independently.
The CLI is **included by default**; it does not need to run continuously. No
Android APK or desktop installer is built or deployed by this repository.

```mermaid
flowchart TD
    Browser[Browser] --> Edge[HTTPS edge]
    Clients[Music clients] --> Edge
    CLI[Bundled CLI - on demand] --> Edge
    Edge -->|/admin/| Admin[Admin UI]
    Edge -->|/auth/ and /assets/| Auth[Auth UI]
    Edge -->|API and compatibility routes| API[Melodee API]
    API --> DB[(PostgreSQL)]
    API --> Media[(Storage Volumes)]
```

## Installation experience

The current release installs on a single Linux host with the following
workflow. Deploy actions need `--candidate` because `versions.lock.json` is a
fully pinned candidate lock, not a qualified release. Do not fill pins with
`latest` or use legacy images.

```sh
git clone https://github.com/melodee-project/melodee.git
cd melodee
python3 scripts/system.py configure --hostname music.example.test
# Review .env; configure DNS, a trusted TLS certificate and mounted storage.
python3 scripts/system.py pull --candidate
python3 scripts/system.py preflight --candidate
python3 scripts/system.py install --candidate
python3 scripts/system.py bootstrap --candidate --name 'Administrator'
```

`status` and `stop` are deliberately outside the qualification gate: they work
without a qualified lock, a candidate opt-in or readable TLS material so a broken
installation can be inspected and shut down. `install --resume --candidate`
continues a partially created project instead of adopting or deleting existing
resources.

**Bundled PostgreSQL is the default.** An existing PostgreSQL server is also a
first-class option: configure
`MELODEE_DATABASE_MODE=external` with `MELODEE_DB_ADMIN_URL` and
`MELODEE_DB_APP_URL`, then run `pull --candidate`, `preflight --candidate` and
`install --candidate`. Melodee connects
to that database, owns only its schema and application data, and never creates,
starts, stops or deletes the external server, its roles or unrelated databases.
The same API image, schema and forward-only migrations are used in both modes.
See [configuration](docs/configuration.md#database-deployment-modes) and
[installation](docs/installation.md#choose-a-database-topology).

`install` applies the initial schema, proves the non-root API can write the
mounted storage, registers `/media/library` as the first Storage Volume, starts
the stack and waits for `/readyz`; `install --resume` continues a partial install
without adopting foreign resources. Visit
`https://<your-host>/auth/bootstrap` to complete the one-time challenge and
establish a durable sign-in method. Storage permissions are group-shared (mode
2770 with `MELODEE_STORAGE_GID`); see [configuration](docs/configuration.md).

The CLI launcher runs the pinned CLI image using the same public HTTPS origin:

```sh
./melodee --help
./melodee doctor
# After enrolling an appropriately scoped automation credential, put the
# private token file in cli-work (mode 0600), not in the repository:
./melodee --token-file /workspace/token server capabilities -o json
```

CLI container interactive credential storage is an unresolved upstream/runtime
integration issue. The native CLI currently supports Linux `systemd-creds`;
no plaintext fallback, host keyring mount, or privileged container is included.

## Local development installation

A complete development stack builds the four first-party components from the
`api/`, `admin-ui/`, `auth-ui/` and `cli/` directories of this repository and runs
them behind one loopback-only HTTPS origin with real PostgreSQL, Mailpit and a
persistent Storage Volume:

```sh
./scripts/dev up
./scripts/dev bootstrap --name 'Administrator'
./scripts/dev fixtures
./scripts/dev verify
```

See [Local development installation](docs/development-local.md) for prerequisites,
commands, TLS trust, persistence and reset. It is a development topology, not a
release installation.

## Documentation

| For operators | For contributors |
| --- | --- |
| [Installation](docs/installation.md) | [Design entry point](design/README.md) |
| [Local development](docs/development-local.md) | [Local dev qualification](design/evidence/local-dev/qualification-2026-12-01.md) |
| [Candidate / recovery / migration qualification](design/evidence/qualification/) | [Owner testing](docs/owner-testing.md) |
| [Configuration and storage](docs/configuration.md) | [Architecture](design/ARCHITECTURE.md) |
| [Command line](docs/cli.md) | [Runtime contracts](design/COMPONENT-CONTRACTS.md) |
| [Operations and troubleshooting](docs/operations.md) | [Roadmap and acceptance](design/ROADMAP.md) |
| [Sidecar metadata discovery](docs/metadata-discovery.md) | [Metadata parser development](docs/metadata-development.md) |
| [Backup and recovery](docs/backup-restore.md) | [Release and qualification policy](design/RELEASE.md) |
| [Upgrades and rollback](docs/upgrades.md) | [Implementation status](design/STATUS.md) |
| [Legacy transition](docs/legacy-migration.md) | [Coding-agent instructions](AGENTS.md) |
| [Website and component docs](website/README.md) | [Legacy .NET archive](website/legacy/README.md) |
| [Publication and rollback](website/CUTOVER.md) | [Website verification](website/VERIFICATION.md) |

## Release and changelog discipline

A version bump and its changelog entries are **one change**. Never land a new
`VERSION` without the matching changelog section.

1. Choose the increment from the change class in
   [ADR-0016](design/ADR/0016-ecosystem-versioning.md): PATCH for a
   backward-compatible correction, MINOR for a backward-compatible addition,
   MAJOR (with `/api/v2`) for a break.
2. Update `VERSION`, `api/VERSION`, the Cargo workspace version and lockfile,
   `versions.lock.json`, the OpenAPI `info.version`/provenance and the component
   release metadata through the documented release process.
3. In the root [`CHANGELOG.md`](CHANGELOG.md), move the pending `[Unreleased]`
   entries under a new `## [<version>] - YYYY-MM-DD` heading and leave a fresh
   `[Unreleased]` section. The root changelog is product-level; add the
   component-level entry under `## <version>` in [`api/CHANGELOG.md`](api/CHANGELOG.md).
4. Re-vendor and regenerate every consumer with `make contracts-generate`.
5. Run `make versions`, `make contracts-check` and `make check`. `make versions`
   fails when the root changelog has no heading for `VERSION`; the API
   `release-version.py` check fails when `api/CHANGELOG.md` lacks its heading.
6. Commit the version files, both changelogs, provenance and generated consumers
   together. A changelog entry that lands after the version bump is a release
   defect, not a follow-up.

## Contributing

`make check` runs the distribution checks (unit tests, version and contract
consistency, Markdown links, nginx template syntax, Compose interpolation with
non-deployable fixture pins) and then every component's own quality gate.
`make check-ci` additionally requires Compose and nginx. Before opening a
release PR, also run `make release-check`: it validates the CI-only surfaces
the local gates skip — the hosted fuzz job (pinned nightly toolchain,
cargo-fuzz build and short runs) and website component content freshness.
Neither gate is end-to-end qualification. All application code lives in this repository under its
component directory. Use `docs/` for user-facing documentation and `design/` for
engineering decisions and evidence.

This repository's distribution artifacts are licensed under the
[MIT License](LICENSE); bundled components and base images keep their own
licenses. See [NOTICE.md](NOTICE.md). Combined-distribution licensing review
remains release blocker D-01.
