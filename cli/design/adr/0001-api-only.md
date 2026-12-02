# ADR 0001 — API-only CLI

Status: inherited architectural constraint. Upstream ADRs 0001–0003, 0005.

The CLI never directly accesses PostgreSQL, storage volumes or identity internals. Canonical Track identity and user state remain server-owned; Release membership and occurrence identity are separate. Imports preserve order/repeats and evidence, not duplicate resolution logic. This avoids inconsistent canonical state and divergent authorization. An independent database-based migration script was rejected. Local inspection is safe preparation only. Consequence: live state changes depend on server contracts.
