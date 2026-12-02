# Starter verification — 2026-12-01

> Historical record. The statement that Docker/Compose was unavailable reflects
> the authoring host at the time. See
> [`2026-12-01-hardening.md`](2026-12-01-hardening.md) for the current gate; this
> file is retained as the original starter evidence.

Scope: local authoring environment, no Docker engine/Compose available. No
component images pulled, built, started, published or tagged. No real music,
NAS, credentials or production data accessed. GitHub repository metadata and
component source files were inspected read-only. The target repository reported
size zero, default branch main and public visibility.

| Check | Result |
| --- | --- |
| `python3 scripts/do-prechecks.py` | 13 unit tests passed, shell launcher syntax passed |
| Compose YAML parsed using PyYAML 6.0.3 | Passed, including resolved anchors, seven service definitions, internal DB network, only edge port and schema-check dependency |
| GitHub workflow and issue template YAML syntax | Passed (not a GitHub Actions execution) |
| Local Markdown link targets | Passed |
| nginx edge template syntax | Passed `nginx -t` with nginx 1.26.3, substituted sample hostname and disposable TLS certificate, local include paths |
| Auth UI adapter template syntax | Passed `nginx -t` with sample internal port and stub security-header include; actual upstream image/include not exercised |
| Local configuration in disposable copy | Created private `.env` (0600), private CLI directory; blocked starter preflight and refused overwriting `.env` |
| Actual Docker Compose interpolation | NOT RUN: Docker/Compose unavailable |
| Published images, live services, both architectures, browser, CLI, storage/ingest, backup/restore, real upgrade | NOT RUN; external and implementation blockers in STATUS.md |

The nginx test validated configuration syntax only, not Docker DNS, routing,
TLS trust, actual upstream images, security policy or the complete edge behavior.
The PyYAML check is not a substitute for the official Compose validator. CI is
configured to require real Compose interpolation. These checks establish a
useful repository baseline, not a deployable candidate or product release.
