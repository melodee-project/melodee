# ADR 0001 — Canonical Catalog and shared membership

**Status:** Accepted direction. **Date:** 2026-11-28. **Decisions:** D02–D09.

## Context

Commercial reissues and compilations repeatedly introduce equivalent audio under different Releases. Compound Artist billing introduces fabricated Artist identities. When listener state attaches to those copies, a favorite appears to disappear when the listener finds another copy. The product's intended interaction is finding and playing a Track by an Artist.

## Decision

Use canonical Artist and Track identities with structured credits. A canonical Release can amalgamate accepted equivalent originals and eligible studio additions from later sources. Virtual Releases have their own metadata and order while referencing shared Tracks, including exclusive Tracks. Every published Release has exactly one main Artist, using the reserved Various Artists identity where appropriate.

Track, Release Membership, Playlist Entry, and Media Asset are distinct concepts. Favorites and history attach to canonical identities. Deliberate materially distinct live, remix, cover and alternate Tracks remain distinct. Native terminology is Artist, Release, Track.

## Consequences

Matching, correction, and concurrent creation become core domain responsibilities. Name normalization and fingerprints supply evidence without becoming universal identity proofs. Adapters may need external occurrence identifiers for clients with a single-parent model, while canonical state remains unified. Merge/split provenance is required; unlimited perfect historical reversal is not promised.

Detailed contract: [Catalog](../../../api/design/architecture/01-catalog.md). Validation: V01–V03 and V07. Acceptance: A01–A11 and A47.

**0.2.0 amendment:** [ADR 0007](0007-quality-assessment.md) governs independent mandatory validation and metadata/audio quality selection; CMA identity remains authoritative.
