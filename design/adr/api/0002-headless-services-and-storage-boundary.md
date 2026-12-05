# ADR 0002 — Headless applications and the database boundary

**Status:** Accepted, with an unconditional binary-data prohibition. **Date:** 2026-11-28. **Decisions:** D10–D15, D30.

## Context

Coupling the API and administrative UI made the previous rewrite harder to work with. The admin UI did not consistently serve editing and platform operations, and the reported database footprint raised concerns about schema efficiency. The user explicitly rejects storing binary objects in a database.

## Decision

Build `melodee-api` as a headless Rust/PostgreSQL modular service. Build admin and auth UI separately. Use the selected React/Vite/Mantine/React Router v7 admin stack, retain/refactor Android and Meloamp, and expose a general-use CLI over the API. Reusable crates depend on narrow domain interfaces rather than on the application executable.

Normalize structured Catalog metadata and justify derived projections/indexes by measured access patterns. **Never store binary objects in any Melodee database. No exceptions.** This covers audio, artwork, thumbnails, uploads, protected credential objects, opaque binary evidence, compressed payloads, and binary objects encoded in text or JSON. Use managed filesystem objects and database metadata/references instead.

## Consequences

File/database publication and backup need explicit consistency and recovery contracts. Auth library persistence must fit the same boundary. Migration checks must catch disguised payloads as well as binary column types. Independent application releases require versioned contracts. Separation does not require each internal domain to become a microservice.

Detailed contract: [SPEC](../../../api/design/SPEC.md), [storage](../../../api/design/architecture/03-storage-and-media.md), [auth](../../../api/design/architecture/06-auth-and-security.md), [clients](../../../api/design/architecture/07-api-and-clients.md). Validation: V04–V07, V11, V20. Acceptance: A30 and A35–A40.

