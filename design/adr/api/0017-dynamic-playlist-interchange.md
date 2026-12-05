# ADR 0017 — Dynamic playlist definition interchange and evaluated snapshots

Status: Proposed — 2026-12-05; owner acceptance pending.
Refines: [ADR 0005](0005-query-and-user-state.md) and
[ADR 0010](0010-ecosystem-versioning.md).
Depends on: proposed [ADR 0014](0014-dynamic-playlist-definitions-and-authority.md),
[ADR 0015](0015-bounded-dynamic-playlist-evaluations.md) and
[ADR 0016](0016-community-rating-membership.md).

## Context

Dedicated playlist import rejects all dynamic definitions. Dynamic export
contains a query and no evaluated entries, while the CLI snapshot alias calls
that same operation. The separate user-state importer supports dynamic MQL,
but does not directly accept the supplied C# files. Native and historical
formats must not silently discard ordering, enabled state or source identity.

## Decision

1. Introduce melodee-dynamic-playlist/1 as a versioned JSON definition format,
   containing source identity, title, description, visibility, active state,
   mqlVersion, mqlQuery and bounded resultPolicy. It contains no evaluated
   entries, owner credentials, grants, consent or destination authority.
   The importing route determines personal versus catalog scope.
2. Keep existing melodee-playlist/1 exports and the existing default export
   operation unchanged. Add explicitly named definition export and
   evaluation-snapshot operations. Make CLI snapshot call the new snapshot
   operation; leave CLI export's existing default behavior compatible.
3. A snapshot is melodee-playlist-snapshot/1 with kind=static, evaluation
   identity/time/mode, ordered occurrence IDs and namespaced canonical
   Track references with bounded descriptive evidence. Snapshot import
   creates a static playlist and never re-executes its source MQL.
   Reuse user-state reconciliation and unresolved-item persistence for
   cross-instance import; never match foreign UUIDs as local identity or
   resolve Tracks from a title alone.
4. Import is server-owned preview then explicit apply. Normalize one bounded
   document into a durable plan, validate MQL and policy, resolve source
   mappings, return exact changes/warnings, and require revision guards for
   replacement. Store normalized semantic metadata, not the raw uploaded
   file. Applying a plan is transactional and idempotent.
5. Scope source mappings by destination personal account or catalog,
   source namespace, instance and source playlist ID. The source UUID is
   provenance, never a new native UUID or an ownership grant. A retired
   source mapping is a tombstone; import cannot reactivate it.
6. Support create, replace and copy import modes. Replace is explicit,
   target-bound and revision-guarded. Copy creates a new identity without
   taking over a source mapping. Identical retries do not create duplicates.
7. Accept the supplied legacy SQL and draft schemaVersion=2 files only
   through a narrow conversion adapter. Recognize the three documented
   favorite/rating predicates, the random order form and supported limit
   bounds. Never execute uploaded SQL or attempt a general SQL translator.
   Unsupported clauses or user-targeting scopes are actionable preview
   errors, not an empty query or silently widened visibility.
8. Preserve native title/description exactly. Translate obsolete vocabulary
   in the three supplied example fixtures and show that normalization in
   preview; do not rewrite arbitrary user prose. Never import rating-sharing
   consent or change source files on the NAS.
9. Use additive v1 operations and optional DTO extensions. Keep mql/1 for
   the existing predicate grammar; the new Boolean field is discoverable
   through its registry. Re-vendor and regenerate all contract consumers
   together. Any discovered incompatible change needs a separate versioning
   decision, not a silent reinterpretation.

## Consequences

Definitions round-trip independently of current membership; snapshots preserve
evaluated order and can become static playlists on another installation.
Importing does not require media access, credentials or an external provider.
New shapes and rejection codes are fixed in the
[implementation plan](../../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md),
with A21 and A77 acceptance coverage.
