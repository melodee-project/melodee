<p align="center"><img src="graphics/logo/png/melodee-circular-badge-256.png" width="120" alt="Melodee logo"></p>

# Melodee

**A self-hosted music management and streaming system.**

This is the official distribution repository for the new Melodee architecture.
Install one product, not four source repositories. The distribution coordinates
independent component releases and supplies a single-host Docker Compose deployment,
configuration, administration tools, documentation and system qualification.

> **Development starter — not yet installable or production-qualified.**
> Version `0.1.0-dev.1` is a repository scaffold, not the first public Melodee
> release. Published component images, compatible runtime contracts and system
> tests are release blockers. See [status](design/STATUS.md) before attempting deployment.
> The established C# implementation remains at [melodee-net](https://github.com/melodee-project/melodee-net).
> Do not use this repository to upgrade a legacy database or media library in place.

## The product

Melodee's Canonical Music Architecture manages Artists, Releases and Tracks,
normalizes and ingests audio, maintains canonical listener state, and exposes
music through native APIs and compatible players. These are component objectives;
the distribution makes no claim of system-level feature parity or qualification yet.

| Included component | Responsibility |
| --- | --- |
| [melodee-api](https://github.com/melodee-project/melodee-api) | Catalog, ingestion, streaming, jobs, authentication and API contracts |
| [melodee-admin-ui](https://github.com/melodee-project/melodee-admin-ui) | Operations and administration |
| [melodee-auth-ui](https://github.com/melodee-project/melodee-auth-ui) | Browser login, bootstrap, authorization and recovery |
| [melodee-cli](https://github.com/melodee-project/melodee-cli) | Bundled, on-demand command-line interface |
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

## Intended installation experience

After a qualified distribution release is available, the following workflow is
intended to install it on a single Linux host. **The starter intentionally
blocks at preflight.** Do not fill missing pins with `latest` or use legacy images.

```sh
git clone https://github.com/melodee-project/melodee.git
cd melodee
python3 scripts/system.py configure --hostname music.example.test
# Review .env; configure DNS, a trusted TLS certificate and mounted storage.
python3 scripts/system.py preflight
python3 scripts/system.py install
python3 scripts/system.py bootstrap --name 'Administrator'
```

`status` and `stop` are deliberately outside the qualification gate: they work
without a qualified lock, image pins or readable TLS material so a broken
installation can be inspected and shut down. `install --resume` continues a
partially created project instead of adopting or deleting existing resources.

The first-install helper applies the initial schema explicitly. Subsequent
starts use `docker compose up -d` with the local configuration and current
schema. Visit `https://<your-host>/auth/bootstrap` to complete the one-time
challenge and establish a durable sign-in method; storage registration and
readiness must be verified before importing media. The CLI launcher runs the
pinned CLI image using the same public HTTPS origin:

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

## Documentation

| For operators | For contributors |
| --- | --- |
| [Installation](docs/installation.md) | [Design entry point](design/README.md) |
| [Configuration and storage](docs/configuration.md) | [Architecture](design/ARCHITECTURE.md) |
| [Command line](docs/cli.md) | [Runtime contracts](design/COMPONENT-CONTRACTS.md) |
| [Operations and troubleshooting](docs/operations.md) | [Roadmap and acceptance](design/ROADMAP.md) |
| [Backup and recovery](docs/backup-restore.md) | [Release and qualification policy](design/RELEASE.md) |
| [Upgrades and rollback](docs/upgrades.md) | [Implementation status](design/STATUS.md) |
| [Legacy transition](docs/legacy-migration.md) | [Coding-agent instructions](AGENTS.md) |

## Contributing

`make check` runs unit tests, the real-nginx edge routing test when nginx is
available, Markdown link checks, nginx template syntax validation, and Compose
interpolation using non-deployable fixture pins. `make check-ci` requires
Compose and nginx; CI runs both on Python 3.11 and 3.13. Neither gate is
end-to-end qualification. All application code stays in its owning component
repository. Use `docs/` for user-facing documentation and `design/` for
engineering decisions and evidence.

This repository's distribution artifacts are licensed under the
[MIT License](LICENSE); bundled components and base images keep their own
licenses. See [NOTICE.md](NOTICE.md). Combined-distribution licensing review
remains release blocker D-01.
