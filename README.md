<p align="center">
  <img src="graphics/logo/png/melodee-circular-badge-256.png" width="128" alt="Melodee logo">
</p>

<h1 align="center">Melodee</h1>

<p align="center">
  <strong>A self-hosted music management and streaming server built on Canonical Music Architecture.</strong>
</p>

<p align="center">
  <a href="https://github.com/melodee-project/melodee/actions/workflows/verify-main-tree.yml">
    <img src="https://github.com/melodee-project/melodee/actions/workflows/verify-main-tree.yml/badge.svg?branch=main" alt="Main verification">
  </a>
  <a href="https://github.com/melodee-project/melodee/actions/workflows/analysis.yml">
    <img src="https://github.com/melodee-project/melodee/actions/workflows/analysis.yml/badge.svg?branch=main" alt="Security analysis">
  </a>
  <a href="https://github.com/melodee-project/melodee/releases">
    <img src="https://img.shields.io/github/v/release/melodee-project/melodee" alt="Latest release">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/github/license/melodee-project/melodee" alt="MIT License">
  </a>
  <a href="api/Cargo.toml">
    <img src="https://img.shields.io/badge/Rust-1.100-orange?logo=rust" alt="Rust 1.100">
  </a>
  <a href="docs/configuration.md#database-deployment-modes">
    <img src="https://img.shields.io/badge/PostgreSQL-17%20%7C%2018-4169E1?logo=postgresql&logoColor=white" alt="PostgreSQL 17 and 18">
  </a>
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#upgrading">Upgrading</a> ·
  <a href="#local-development">Local Development</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="https://melodee.org">Website</a>
</p>

---

Melodee is an open-source, single-host music server and catalog management platform. It separates canonical musical identity (**Artists**, **Releases**, and **Tracks**) from physical audio files so remasters, reissues, and greatest-hits collections never duplicate your audio library or break favorites and playlists.

This repository ships the complete official Melodee distribution — Rust API, React Admin UI, dedicated Auth UI, bundled CLI, Docker Compose deployment, and documentation — published as multi-architecture (`linux/amd64`, `linux/arm64`) container images on GHCR.

<p align="center">
  <img src="docs/assets/readme/admin-tour.gif" alt="Animated walkthrough of the Melodee Admin UI showing the Dashboard Overview, Library Artists, Library Releases, and Storage Locations views" width="900">
</p>

<p align="center">
  <em>Melodee Admin UI tour: Dashboard Overview, Canonical Artists, Releases, and Storage Locations (captured with synthetic fixture data).</em>
</p>

<details>
<summary>View static Dashboard Overview screenshot (motion-free)</summary>
<p align="center">
  <img src="docs/assets/readme/admin-overview.png" alt="Melodee Admin UI Dashboard Overview showing catalog counts, active ingest jobs, storage summary, and API health" width="900">
</p>
</details>

## Features

### Canonical Music Catalog & Curation
- **Canonical Music Architecture (CMA):** Stable identities for Artists, Releases, and Tracks independent of physical file paths or formats.
- **Melodee Quality Score (MQS):** Deterministic audio and metadata quality scoring with automatic preferred-asset selection.
- **Editorial Curation:** Revision-checked Artist and Release editors, Release aliases, Virtual Releases, scoped field/asset locks, review queues, and audited Artist/Release/Track merge and split workflows.

### Multi-Protocol Streaming & Listening
- **Native OpenAPI 3.1 API (`/api/v1`):** Direct byte-range streaming, deterministic seeded random playback, explicit and inferred Now Playing presence, favorites, ratings, and listener profiles.
- **Compatibility Adapters:** Built-in **OpenSubsonic (1.16.1)** and music-focused **Jellyfin** protocol adapters for existing desktop and mobile players.
- **Dynamic Playlists (MQL):** Policy-backed dynamic playlists with Melodee Query Language evaluation, live counts, and import/export.
- **Public Profiles & Sharing:** Opt-in public listener profiles and time-bounded public share links.

### Ingestion, Artwork & Local MusicBrainz Mirror
- **Automated Ingestion Pipeline:** Inbound directory watchers, full-decode verification, MP3 preservation or normalization, Chromaprint fingerprinting, and a shared sidecar metadata engine (`.cue`, `.nfo`, `.m3u`, `.sfv`, `.pls`, `.xspf`, `.lrc`, rip logs, AccurateRip).
- **Artwork Discovery & Management:** Purpose-aware artwork search, Cover Art Archive and external provider support, WebP/JPEG/PNG uploads, HTTPS URL fetching with safe redirect validation, locks, and revision restore.
- **Optional Local MusicBrainz Mirror:** Sync MetaBrainz full-export and Cover Art Archive dumps into a separate PostgreSQL database (`melodee_musicbrainz`, excluded from catalog backups) for fast local Artist/Release ID lookup, ingestion enrichment, and cover matching.

### Operations & Security
- **Dedicated Auth UI:** Passkeys (WebAuthn), magic links, Google sign-in, installation bootstrap, device authorization, automation tokens, and compatibility credentials behind a single same-origin HTTPS edge.
- **Multi-Volume Storage:** Priority and free-space placement across multiple Storage Volumes with copy-verify-switch moves between disks.
- **Built-in Observability:** **System → View Logs** (bounded in-memory server log viewer with search/level/component filtering and secret redaction), System Doctor, effective Configuration view, and configurable pagination (`MELODEE_DEFAULT_PAGE_SIZE`, `MELODEE_MAX_PAGE_SIZE`).

## Architecture

Melodee runs as four independently versioned first-party containers behind one nginx HTTPS edge, backed by PostgreSQL (17 or 18) and mounted media Storage Volumes.

```mermaid
flowchart TD
    Browser[Browser] --> Edge[nginx HTTPS Edge]
    Clients[Native / OpenSubsonic / Jellyfin Clients] --> Edge
    CLI[Bundled CLI - on demand] --> Edge
    Edge -->|/admin/| Admin[Admin UI]
    Edge -->|/auth/ and /assets/| Auth[Auth UI]
    Edge -->|/api/v1, /rest, /Audio| API[Melodee API]
    API --> DB[(PostgreSQL 17/18)]
    API --> Media[(Storage Volumes)]
```

| Component | Versioning | Responsibility | Docs |
| --- | --- | --- | --- |
| [`api/`](api/) | SemVer | Catalog, ingestion, streaming, jobs, auth, compatibility adapters, and authoritative OpenAPI 3.1 contract | [API docs](api/docs/) |
| [`admin-ui/`](admin-ui/) | CalVer | Administration, catalog curation, artwork, jobs, storage, and server logs | [Admin UI docs](admin-ui/docs/) |
| [`auth-ui/`](auth-ui/) | CalVer | Browser sign-in, bootstrap, passkeys, recovery, and device consent | [Auth UI docs](auth-ui/docs/) |
| [`cli/`](cli/) | CalVer | Bundled, on-demand command-line client and offline metadata diagnostics | [CLI docs](cli/docs/) |
| PostgreSQL | `17` / `18` | Persistent catalog, listener, and operational state (bundled or external) | [Database modes](docs/configuration.md#database-deployment-modes) |
| nginx | `1.29` | Single same-origin HTTPS gateway and routing | [Configuration](docs/configuration.md) |

> **Ecosystem clients & legacy archive:** Android / Android Auto (`melodee-android-app`), MeloAmp (`meloamp`), and the original C#/.NET implementation ([melodee-net](https://github.com/melodee-project/melodee-net)) live in separate repositories. Do not point this distribution at a legacy `.NET` database or media directory in place — see [Legacy Migration](docs/legacy-migration.md).

## Quick Start

### Prerequisites
- Linux host (`x86_64` or `arm64`) with **Docker Engine** and **Docker Compose v2**
- **Python 3.10+** (for `scripts/system.py`)
- A domain name and TLS certificate (or an upstream reverse proxy in `proxy-front` mode)

### Install on a Single Host

```sh
git clone https://github.com/melodee-project/melodee.git
cd melodee

# 1. Generate a private .env (bundled PostgreSQL is the default)
python3 scripts/system.py configure --hostname music.example.test

# Review .env and configure DNS, TLS certificates, and mounted media storage paths.

# 2. Pull published multi-arch images from GHCR and verify configuration
python3 scripts/system.py pull --candidate
python3 scripts/system.py preflight --candidate

# 3. Initialize schema, register the first Storage Volume, and start the stack
python3 scripts/system.py install --candidate

# 4. Create the initial administrator bootstrap challenge
python3 scripts/system.py bootstrap --candidate --name 'Administrator'
```

Open `https://<your-host>/auth/bootstrap` to complete the one-time bootstrap challenge and enroll a passkey or sign-in method, then manage your server at `https://<your-host>/admin/`.

- **External PostgreSQL (17 or 18):** Pass `--database-mode external --db-admin-url ... --db-app-url ...` to `configure`. Melodee manages only its own schema and never modifies the external server lifecycle. See [Installation](docs/installation.md#choose-a-database-topology).
- **Reverse-proxy deployments:** Pass `--edge-mode proxy-front --edge-port 5000` when terminating TLS at an upstream proxy.
- **Note on `--candidate`:** Release images are published to GHCR and pinned by multi-arch digest in [`versions.lock.json`](versions.lock.json); `--candidate` opts into the pinned candidate manifest until formal external qualification completes (see [`design/STATUS.md`](design/STATUS.md)).

### Bundled CLI

The pinned CLI image runs on demand against your server via `./melodee`:

```sh
./melodee --help
./melodee doctor
./melodee --token-file /workspace/token server capabilities -o json
```

See [Command Line Guide](docs/cli.md) for automation token setup and offline metadata inspection (`melodee metadata scan`).

## Upgrading

Update a running installation in one command. `system.py update` automatically takes a full PostgreSQL backup, verifies the archive with `pg_restore -l`, syncs the pinned image digests from `versions.lock.json` into `.env` (preserving all custom settings), pulls the new images, and restarts the stack:

```sh
git pull --ff-only
python3 scripts/system.py update --candidate
```

See [Upgrades and Rollback](docs/upgrades.md) and [Backup and Recovery](docs/backup-restore.md) for details.

## Local Development

Build and run all four components locally behind a loopback HTTPS gateway with PostgreSQL, Mailpit, and synthetic fixtures:

```sh
./scripts/dev up
./scripts/dev bootstrap --name 'Administrator'
./scripts/dev fixtures
./scripts/dev verify
```

Run the repository quality gate before opening a pull request:

```sh
make check            # distribution checks + component gates
make contracts-check  # verify OpenAPI contract parity across all consumers
make versions         # verify product/component version consistency
```

See [Local Development Guide](docs/development-local.md) for prerequisites, toolchain versions, and reset commands.

## Documentation

| For Operators | For Contributors & Architects |
| --- | --- |
| [Installation Guide](docs/installation.md) | [Architecture Overview](design/ARCHITECTURE.md) |
| [Configuration & Storage](docs/configuration.md) | [Architecture Decision Records (ADRs)](design/ADR/README.md) |
| [Operations & Troubleshooting](docs/operations.md) | [Component Contracts](design/COMPONENT-CONTRACTS.md) |
| [Artwork Manager](docs/artwork-manager.md) | [Release & Versioning Policy](design/RELEASE.md) |
| [Sidecar Metadata Discovery](docs/metadata-discovery.md) | [Implementation Status](design/STATUS.md) |
| [Command Line (CLI)](docs/cli.md) | [Local Development](docs/development-local.md) |
| [Backup & Recovery](docs/backup-restore.md) | [Changelog](CHANGELOG.md) |
| [Upgrades & Rollback](docs/upgrades.md) | [Engineering Instructions](AGENTS.md) |
| [Legacy Migration](docs/legacy-migration.md) | [Security Policy](SECURITY.md) |

Full rendered documentation and the interactive OpenAPI reference are published at [melodee.org](https://melodee.org).

## Contributing & Releases

- Work on a branch and open a pull request against `main` — `make check` runs unit tests, lint, OpenAPI contract checks, Compose interpolation, and nginx verification.
- Component versions are tracked independently (API on SemVer; Admin UI, Auth UI, and CLI on CalVer) and prepared via `python3 scripts/release.py plan|cut`.
- Pushing a verified `v<SemVer>` release tag automatically builds and publishes multi-arch (`amd64`/`arm64`) images to GHCR.

## License

Melodee's distribution artifacts are licensed under the [MIT License](LICENSE). Bundled components and container base images retain their respective licenses; see [NOTICE.md](NOTICE.md).
