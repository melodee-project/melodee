# ADR 0014 — Dynamic playlist definitions, lifecycle and management authority

Status: Proposed — 2026-12-05; owner acceptance pending.
Refines: [ADR 0005](0005-query-and-user-state.md), D21–D22, and
[ADR 0009](0009-browser-session-boundary.md).

## Context

The current backend saves validated MQL, but cannot save a result policy or an
inactive state. Mutations are owner-only. A catalog administrator therefore has
no explicit authority to maintain an installation-wide template created by
another administrator. Granting administrators access to every private personal
playlist would exceed that need. The owner has requested a complete phased
implementation plan including Admin UI management and C# example conversion.

This is a new proposal, not a reconstruction or acceptance of current behavior.
The [implementation plan](../../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md)
defines exact requests, defaults, tests and compatibility behavior.

## Decision

1. Keep static, concert and dynamic playlists in the existing playlist model.
   Dynamic membership remains server-validated MQL; a stored membership list
   never becomes the definition.
2. Add immutable managementScope: personal or catalog. Existing rows are
   personal. Personal playlists retain owner-only mutation. Catalog templates
   are maintained through administrative endpoints by an effective
   admin_catalog capability; native owner routes cannot mutate catalog scope.
   The original account_id remains creation attribution, not exclusive catalog
   editing authority. No administrator gains access to another account's
   private personal playlist.
3. Add isActive, default true. Inactivation preserves identity, definition,
   artwork and revision history; deletion uses existing retirement semantics.
   Retired definitions cannot be reactivated. Ordinary listeners cannot
   discover inactive definitions. Owners and authorized catalog managers can
   inspect inactive metadata, but cannot start saved evaluations until active.
   Unsaved management previews are allowed and explicitly labeled.
4. Add resultPolicy with order and maxTracks. Orders are title_asc, title_desc,
   random, play_count_desc, last_played_desc and rating_desc. maxTracks is an
   integer from 1 through 1,000. New Admin UI definitions explicitly use random
   and 100; default to private and inactive until the user chooses activation.
   MQL text remains a predicate language: SQL ordering and limit clauses are
   not added to its grammar.
5. Preserve existing /api/v1 behavior for definitions without resultPolicy.
   Their persisted policy is null and legacy detail evaluation retains its
   title-ordered keyset behavior. New evaluation-session operations require
   an explicit bounded policy; an old definition must be upgraded by an
   explicit revisioned save before using those operations. Do not silently
   truncate or randomize legacy definitions.
6. Public means visible to authenticated accounts; it does not create an
   anonymous share. Private catalog templates are visible only to effective
   catalog administrators. Personal public queries always use the requesting
   listener's private state, never their creator's state.
7. Require revision guards on edits, activation and retirement. Use explicit
   set-active operations, never toggle semantics. Scope cannot be edited;
   copying into a different scope creates a new identity.
8. Catalog management requires catalog.admin.read/write automation scopes and
   live admin_catalog authority. Personal operations use listener.read/write.
   Interactive browser writes retain the current cookie, origin and CSRF
   contract. No new administrative capability or automation scope is needed.
9. Record successful catalog mutations in the existing operations audit
   mechanism using actor, target, revision and changed-field names. Do not
   log raw MQL, imported documents, ratings or result Track IDs.

## Consequences

The schema change is additive. Existing private playlists stay private, existing
clients keep their behavior, and installation templates have an explicit
management boundary. The UI can offer create, edit, duplicate, activate,
deactivate and delete without impersonation or direct database access.

The proposal requires API and client contract work. It does not authorize a
release, production import, migration of the owner's library, or acceptance of
this ADR. Acceptance criteria include A15–A17, A21 and A77.
