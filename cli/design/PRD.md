# Product requirements — Melodee CLI

Version 2026.11.0-rc.1 · 2026-11-30 · native API contract 1.0.1 · upstream CMA baseline 0.2.0

## Goal and scope

Deliver a fast, scriptable, independent Rust client for native Melodee. The first users are operators, migration owners, developers and listeners maintaining favorites, playlists and concert sets. The CLI is also the first external native contract consumer. It is not a database utility, a replacement for the Admin UI, or a player/downloader.

The project follows APP-05/APP-06, CMA, MQS and reporting-by-design from [upstream PRD](https://github.com/melodee-project/melodee/blob/main/api/design/PRD.md). The server owns identity, authorization, transactions, policy and durable effects. Local tools may inspect and prepare files but may not claim canonical resolution. Production cutover remains an upstream milestone.

| ID | Requirement | Delivery |
|---|---|---|
| CLI-01 | Install one native executable `melodee`; independent versioning, help, shell completion, fast command startup | C0/C1 |
| CLI-02 | Named server profiles, active selection, explicit override, XDG, no secrets in TOML; secure connection defaults | C1 |
| CLI-03 | Human tables, machine JSON and suitable CSV reports, deterministic exit behavior; automation without prompts | C1 onward |
| CLI-04 | Liveness vs readiness distinction; versioned capability discovery and compatibility negotiation once published | C1/C3 |
| CLI-05 | Read-only legacy source inspection, bounded untrusted input, manifest/checksum/source schema validation before semantic migration | C2/C5 |
| CLI-06 | Portable static Playlist preserves order, repeated occurrences, contextual metadata; Dynamic Playlist definition separate from snapshot | C2/C5 |
| CLI-07 | Concert set list: performing Artist, Track title, sections, cover intent, studio by default; never silently substitute; human review and resumable resolution | C2/C5 |
| CLI-08 | Canonical Track favorites and listening history migration: explicit user mapping, preserve ambiguous/unmatched inputs, non-overlapping historical facts | C5 delivered |
| CLI-09 | Create, append, replace are explicit modes; reviewed preview, authorized apply, revision guard, idempotent receipt, durable progress, resume and result | C5 delivered |
| CLI-10 | Native Catalog search/inspect including Artist credits, canonical Track results and correct personal state; no duplicated business logic | C3 |
| CLI-11 | Secure native device login/logout, upstream-qualified browser consent, scoped automation/device flows, credential storage/revocation, and no invented refresh; separate interactive session with published rotation | C4 delivered |
| CLI-12 | MQL discover/validate/execute, versioned definitions, authorization and safe server execution; no invented local grammar | C5 delivered |
| CLI-13 | Authorized operations: reports/CSV, jobs/SSE, Storage Volumes, duplicate review, MQS/quality, corrections/legacy, artwork; destructive safeguards, bounded exports and truthful freshness/coverage | C6 |
| CLI-14 | Routine local tests isolated from PostgreSQL and production resources; contract fixture and actual service verification separate | all |
| CLI-15 | Review dependency licenses and lockfile, reproducible distribution, security review, multi-arch qualification, installation and upgrade docs | C7 prepared; ARM64 runtime qualification external |

## Explicit exclusions

No offline downloads or audio file caching, direct media access, direct DB import, background server scheduling logic, raw SQL/MQL execution, independent canonical resolver, untyped/arbitrary HTTP escape hatch, or secret-bearing migration fixtures. The typed `admin api OPERATION_ID` dispatch is restricted to operations present in the pinned contract. Local draft versions are not guarantees of eventual native wire compatibility. Exact production performance thresholds are measured and approved later; early tests should stay fast and memory bounded.
