# ADR 0005 — Integrated dynamic playlist management

Status: Proposed — 2026-12-05; owner acceptance pending.
Refines: [ADR 0003](0003-single-repository-consolidation.md).
Depends on: proposed API ADRs
[0014](api/0014-dynamic-playlist-definitions-and-authority.md),
[0015](api/0015-bounded-dynamic-playlist-evaluations.md),
[0016](api/0016-community-rating-membership.md) and
[0017](api/0017-dynamic-playlist-interchange.md).

## Context

The owner has explicitly requested full Dynamic Playlist management in the
Admin UI: create, edit, delete, import, export and activate/deactivate, with a
phase-by-phase implementation specification. The existing Operations design
kit deferred playlist editing in the absence of product authorization. That
assumption no longer describes the requested scope.

The backend remains authoritative; browser applications and the CLI remain
independent API consumers. The C# and retained native clients are separate
repositories and are not changed by this plan.

## Decision

1. Add Dynamic Playlists under the existing Library navigation, mounted at
   /admin/library/playlists. Use existing Mantine controls, Melodee branding,
   Operations tokens and responsive/accessibility patterns. Extend the
   component design inventory, screen specification and acceptance matrix.
2. Provide catalog-template, current-user and shared-definition views.
   Catalog administrators manage catalog templates. Current users manage
   their own personal definitions; another account's public personal
   definition is read-only and can be copied. Private personal definitions
   never become visible through the administrative view.
3. Provide new/edit/detail routes, explicit validation and preview, active
   state controls, duplicate, revision-aware deletion, JSON upload/paste
   import with preview/apply, definition download, and evaluated snapshot
   download. Distinguish definitions from evaluated Tracks everywhere.
   A complete workflow must have real API-backed behavior.
4. Keep AuthBoundary around the complete application. No navigation, draft
   preview or protected request may render before session and capability
   authorization. Continue using the Auth UI and validated same-origin
   continuations. Add no credential or impersonation controls.
5. Use the registry for MQL field assistance, and server responses for all
   semantic validation, query evaluation, ownership and policy. An editor
   must not become a separate MQL parser. Keep unsaved MQL and uploaded
   documents out of URLs, persistent browser storage and telemetry.
6. Add a current-account rating-sharing control with explicit explanation,
   wired only to the self-service consent resource from API ADR 0016.
   Administrators cannot consent on another listener's behalf.
7. Deliver matching API and CLI workflows, and route OpenSubsonic and
   Jellyfin dynamic reads through the shared evaluation service. Do not
   add an all-in-one runtime, broker, database, workspace manager or shared
   package. Do not modify Android, MeloAmp or C# repositories.
8. Verify API/contract/unit/database/protocol behavior, real disposable
   browser workflows, both themes, keyboard/accessibility, responsive
   layouts and bounded scale. Record external device qualification
   separately; do not promote backend-only evidence to product parity.

## Consequences

The owner can manage installation-wide definitions through the browser without
editing files on a mounted media volume. The
[phase plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) is the execution
specification and status ledger. Its phases remain unimplemented until their
stated evidence exists; documenting or accepting this ADR is not completion
of the feature or permission to publish or deploy.
