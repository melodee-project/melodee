---
title: Canonical Music Architecture
---

The new Melodee is organized around canonical music identity. The API, rather than each client, owns catalog relationships and listener state.

| Concept | Meaning |
| --- | --- |
| Artist | An identified contributor or performing entity in the catalog. |
| Release | A canonical collection of Tracks; edition and source differences are handled by the catalog's rules. |
| Track | Canonical playable music identity. Use **Track**, not Song, in product terminology. |
| Storage Volume | Registered storage with verified identity, distinct from the catalog database. |
| Inbound | Media entering an inspected, normalized and duplicate-aware ingestion workflow. |
| Virtual Release | A collection referencing canonical Tracks instead of creating redundant media copies. |
| Listener state | Favorites, ratings, playlist entries and playback history owned by the server. |

These describe the architectural direction, not proof that every migration or edge case is qualified. Duplicate detection, release membership and identity changes must be verified with the authoritative API contract and real media evidence. Do not merge tracks solely because normalized names match.

MQL is server-owned. Clients request validation or execution from the API rather than independently interpreting MQL. See the [API resources](api.md) and [CLI guide](../cli.md).
