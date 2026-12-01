# Hardening verification — 2026-12-01

Scope: `0.1.0-dev.1` local gate on a Fedora 45 authoring host. No Melodee component image
was pulled, built, started, published or tagged; no browser, real media, NAS,
credentials or production data was used. All generated `.env`, TLS, nginx prefix
and stub resources were disposable and outside the repository.

## Environment

| Item | Value |
| --- | --- |
| Python | 3.15.2 (gate also targets 3.11/3.13 in CI) |
| Docker Engine | 29.9.3 |
| Docker Compose | 5.8.0 |
| nginx (syntax/routing check) | 1.31.10 from a pre-existing local `nginx:alpine` image, used only as a test tool via a temporary host-network wrapper |
| openssl | system `openssl` |
| ruff / shellcheck | 0.15.14 / 0.11.0 |

The local nginx wrapper mounts `/tmp` and runs as the invoking UID; it is a test
convenience, **not** a distribution image pin. CI installs Ubuntu's `nginx-light`
and runs the same tests without a wrapper.

## Results

| Check | Command | Result |
| --- | --- | --- |
| Unit, static and edge-routing gate | `PATH=… python3 scripts/do-prechecks.py --require-compose --require-nginx` | PASS: 29 tests, Compose interpolation, Markdown links, `nginx -t` edge+Auth UI |
| Edge routing (real nginx, synthetic upstreams) | included in the gate | PASS: redirects, route precedence, path preservation, 404 catch-all, host rejection 421, `X-Forwarded-For` overwrite, public-share 429 |
| Lint | `make lint` | PASS: ruff and shellcheck |
| Compose render | fixture pins, no pull/start | PASS: 7 services, proxy only published port, internal DB network, `schema-check` has no media binds and only the database network, `init: true` on long-running services |
| Lifecycle, disposable copy | `configure`, `status`, `stop`, `preflight`, `install --resume` | PASS for intended behavior: status/stop return 0 without pins or TLS; preflight and install remain blocked by the starter lock |
| nginx templates | `scripts/do-static-extras.py` | PASS: edge and Auth UI templates, synthetic hostname/port and disposable certificate |

## Not run (explicit)

- Component image pulls, entrypoint/port/healthcheck/assets/UID-GID behavior.
- Browser login, bootstrap challenge, passkey, CSRF, admin handoff.
- Ingest, normalization, playback, jobs, storage registration, NAS identity.
- Backup/restore, interrupted install, upgrade/rollback.
- arm64 and real hardware/resource/soak checks.
- GitHub Actions execution (workflow is authored; local equivalents were run).

These remain D-01 through D-11 in [`../STATUS.md`](../STATUS.md). A green local
gate is not runtime or release qualification.

## Sanitization

No `.env`, token, bootstrap challenge, private key, media file or host path was
committed or included here. Test certificates are generated per run and deleted;
the repository's `.gitignore` excludes local configuration and generated data.
