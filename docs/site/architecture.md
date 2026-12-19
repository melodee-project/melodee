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
| [melodee](https://github.com/melodee-project/melodee) | Product source repository, version pins, deployment, qualification and this website. |
| [`api/`](https://github.com/melodee-project/melodee/tree/main/api) | Canonical catalog, media ingestion and delivery, identity, jobs and contracts. |
| [`admin-ui/`](https://github.com/melodee-project/melodee/tree/main/admin-ui) | Browser-based operator workflows. |
| [`auth-ui/`](https://github.com/melodee-project/melodee/tree/main/auth-ui) | Browser login, consent, account security and anonymous public listener profiles; the API owns identity. |
| [`cli/`](https://github.com/melodee-project/melodee/tree/main/cli) | Native command line, included on demand in the distribution. |

Browser applications are served on the same HTTPS origin. The CLI and listener clients communicate through the API, never directly with PostgreSQL or registered storage. The Admin UI and Auth UI are not independent identity or catalog servers.

Internal design decisions are maintained under `design/` at the repository root and inside each component directory; they are not automatically published as operator documentation.
