# ADR 0005 — MQL and portable canonical user state

**Status:** Accepted direction. **Date:** 2026-11-28. **Decisions:** D21–D24.

## Context

Listeners expect favorites to follow a Track across Releases. Concert playlists require precise order, multiple Artists and intentional repetitions. The historical source has already been exported, while its examples do not prescribe the new schema. Genres mainly serve simple exclusions such as avoiding Christmas content in automatic playback.

## Decision

Make MQL a typed, bounded server capability and the basis of every Dynamic Playlist. Static playlist entries preserve their own occurrence identity. Provide permanent API/CLI import and export for playlists and listener state, with namespaced mappings, previews, conflict policy, repeatability and pending resolution.

Evaluate private query fields for the requesting user. Use canonical identities for state and statistics. Keep a fixed genre registry with an explicit Christmas category and per-user automatic-playback exclusions. Retain charts, native scrobbling and public sharing in production scope.

## Consequences

Public query definitions do not imply public personal state. Legacy cumulative counts and detailed events require overlap reconciliation. Cross-instance IDs need evidence mappings. A merge must not collapse intentional playlist repetitions, resurrect a newer unlike, or double-count history. Imported account privileges and credentials are outside ordinary listener-state import.

Detailed contract: [query](../../../api/design/architecture/02-query-and-playlists.md), [clients](../../../api/design/architecture/07-api-and-clients.md), [migration](../../../api/design/architecture/08-migration.md). Validation: V08–V09, V14–V15, V18. Acceptance: A13–A23, A47–A49.

**0.2.0 amendment:** [ADR 0008](0008-reporting-by-design.md) governs canonical listening/statistical data capture and report coverage/privacy.
