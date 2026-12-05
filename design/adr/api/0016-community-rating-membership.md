# ADR 0016 — Consent-based community rating membership in MQL

Status: Proposed — 2026-12-05; owner acceptance pending.
Refines: [ADR 0005](0005-query-and-user-state.md), as amended by
[ADR 0008](0008-reporting-by-design.md).
Depends on: proposed [ADR 0015](0015-bounded-dynamic-playlist-evaluations.md).

## Context

The supplied C# Rated Songs definition selects a Track when any user has rated
it. The draft anyRating expression has no Rust equivalent. Using the requesting
listener's rating changes the definition's meaning; querying every private
rating would expose facts the accepted query architecture requires protecting.
The earlier evaluation's aggregate.rating_count spelling was an illustrative
proposal, not an accepted field or a promise to expose counts.

## Decision

1. Add one non-null Boolean MQL field: community.has_rating. It is true iff
   at least one active account that has explicitly opted into community
   playlist rating sharing has a current 1–5 rating for the canonical Track.
   Use EXISTS semantics, not a join that duplicates Tracks.
2. Add a separate current-account consent resource,
   /api/v1/listener/community-sharing, with shareRatingsWithCommunity,
   revision and updatedAtMillis. Missing consent is false. No other listener,
   administrator, imported preference document or playlist definition can
   opt an account in. Explicit authenticated self-service writes use the
   existing listener.write scope and browser CSRF contract.
3. Opt-in shares only the existence of rating participation for community
   playlist selection. The field exposes no account identifier, rating
   value, exact contributor count or play history. All authenticated
   listeners may query it. No admin bypass includes opted-out accounts.
4. Update consent and its revision atomically. In the same transaction,
   increment a singleton playlist privacy epoch when consent changes or
   account active/disabled status changes. Community-dependent evaluation
   pages recheck that epoch and reject stale sessions. Clearing a rating
   affects new evaluations; already evaluated membership remains a
   point-in-time fact until expiry unless consent is withdrawn.
5. Keep preference.favorite, preference.rating and history fields
   current-account-only. Add registry scope/cost/sort metadata without
   changing existing field spellings or their MQL semantics. community is
   not a general aggregation, account-selection or SQL escape hatch.
6. Convert the legacy anyRating:>0 or equivalent approved SQL template to
   community.has_rating = true. Import preview must warn that contributors
   are now opt-in. Require acknowledgement of that specific semantic change
   before apply, and preserve the warning in the apply receipt.
7. Do not add imported C# cumulative play totals to qualified listening
   events. Top-played sorting in this implementation uses the existing
   history.play_count definition. Historical reconciliation remains governed
   by ADR 0008; it requires separate evidence rather than an implicit sum.

## Consequences

The three example playlists have exact documented conversions, while the
community example has a deliberate, visible privacy difference from unrestricted
legacy SQL. With no consenting contributors it is empty; the UI must explain
that outcome. Consent is independent of owning or publishing a playlist.

This is a proposed privacy choice requiring owner acceptance before
implementation. It is not evidence that all existing listeners consented.
The [plan](../../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) specifies
API/CLI/current-administrator consent controls and tests for A16 and A77.
