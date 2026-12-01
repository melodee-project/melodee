---
title: System architecture
---

The official distribution targets a single Linux host and a Docker Compose topology. The following is the intended service boundary; consult the release manifest for the supported combination and [installation](../installation.md) for qualification constraints.

```mermaid
flowchart TD
  Browser[Browser] --> Edge[HTTPS edge]
  Clients[Listening clients] --> Edge
  CLI[On-demand CLI] --> Edge
  Edge --> Admin[Admin UI]
  Edge --> Auth[Auth UI]
  Edge --> API[Melodee API]
  API --> DB[(PostgreSQL)]
  API --> Storage[(Registered storage)]
```

| Component | Responsibility |
| --- | --- |
| [melodee](https://github.com/melodee-project/melodee) | Product distribution, version pins, deployment, qualification and this website. |
| [melodee-api](https://github.com/melodee-project/melodee-api) | Canonical catalog, media ingestion and delivery, identity, jobs and contracts. |
| [melodee-admin-ui](https://github.com/melodee-project/melodee-admin-ui) | Browser-based operator workflows. |
| [melodee-auth-ui](https://github.com/melodee-project/melodee-auth-ui) | Browser login, consent and account security; the API owns identity. |
| [melodee-cli](https://github.com/melodee-project/melodee-cli) | Native command line, included on demand in the distribution. |

Browser applications are served on the same HTTPS origin. The CLI and listener clients communicate through the API, never directly with PostgreSQL or registered storage. The Admin UI and Auth UI are not independent identity or catalog servers.

Internal design decisions are maintained under `design/` in the repositories and are not automatically published as operator documentation.
