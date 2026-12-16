---
title: Welcome to Melodee
sidebar_label: Overview
---

Melodee is an open-source, self-hosted music management and streaming system. This documentation describes the new Rust-based official distribution, not the original C# implementation. The current product and contract version is **1.13.0**.

## What is included

The distribution coordinates the API, Admin UI, Auth UI, on-demand CLI, PostgreSQL and HTTPS edge as one product. Listener applications are independently installed. See [architecture](architecture.md) for component responsibilities.

:::caution Release status
The current documentation describes the **1.13.0 candidate** distribution. `versions.lock.json` status is `candidate`: all six images are pinned by immutable digest, currently pointing at the published 1.12.0 first-party images; the 1.13.0 images are pending publication. Publication is not production qualification. Check [releases](/releases/) and the [installation guide](../installation.md) for actual availability, and read status (`design/STATUS.md` in the source repository) before deployment. Do not use an unqualified source checkout to upgrade an existing library.
:::

## Choose your path

- [Installation](../installation.md) — prerequisites, first-run storage registration and current availability.
- [Configuration](../configuration.md) — private settings and storage boundaries.
- [Core concepts](concepts.md) — canonical Tracks, Releases and listener state.
- [Operations](../operations.md) — readiness and troubleshooting.
- [Listening clients](clients.md) — native applications and compatibility interfaces.
- [Components and compatibility](components.md) — pinned source revisions, status and unqualified compatibility declarations.
- [CLI](../cli.md) — command-line access and authentication limitations.
- [Legacy transition](../legacy-migration.md) — retain an existing .NET deployment while evaluating the rewrite. The reviewed [legacy .NET documentation archive](/legacy/) preserves the original Jekyll site.

The distribution repository is the authority for coordinated system releases. Individual component repositories remain the authorities for their code, contracts and implementation evidence.
