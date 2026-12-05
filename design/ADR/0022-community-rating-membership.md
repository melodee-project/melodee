---
id: ADR-0022
title: "Consent-based community rating membership in MQL"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - privacy
  - ratings
  - query
  - consent
summary: "Defines a consent-based community.has_rating MQL field and a self-service sharing resource with privacy-epoch invalidation."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in session on 2026-12-05: proceed to make the recommended changes on the ADRs needing approval and approve the ones recommended for approval."
status_authority: "Project owner"
status_reference: "Owner instruction in session on 2026-12-05: proceed to make the recommended changes on the ADRs needing approval and approve the ones recommended for approval."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
  - ADR-0014
related_adrs:
  - ADR-0005
  - ADR-0011
  - ADR-0014
  - ADR-0021
  - ADR-0023
legacy_ids:
  - "api/0016"
  - "design/adr/api/0016-community-rating-membership.md"
qualification: "Accepted on 2026-12-05 under the owner instruction. Acceptance is not evidence that any existing listener consented; opt-in remains false by default, implementation remains separate and no production import or release is authorized."
---

# ADR 0022 — Consent-based community rating membership in MQL

## 1. Context and problem statement

The supplied C# Rated Songs definition selects a Track when any user has rated
it. The draft `anyRating` expression has no Rust equivalent. Using the requesting
listener's rating changes the definition's meaning; querying every private rating
would expose facts the accepted query architecture requires protecting. The
earlier evaluation's `aggregate.rating_count` spelling was an illustrative
proposal, not an accepted field or a promise to expose counts.

The problem is a privacy collision inside a query language. The legacy definition
expresses "someone in the community rated this", but the accepted query model
([ADR-0011](0011-query-and-user-state.md)) keeps personal ratings private and
evaluates private fields for the requesting user. Any direct translation either
changes the definition's meaning or exposes personal facts. A new field, explicitly
consent-based, is the only way to preserve the definition's intent without turning
a query into a disclosure mechanism.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The C# Rated Songs definition must have a faithful conversion | Recorded context in this ADR | A community membership field is required |
| Personal ratings stay private to their owner | Recorded context in this ADR; [ADR-0011](0011-query-and-user-state.md) | The field exposes only participation existence, not values |
| Private query fields are evaluated for the requesting user | [ADR-0011](0011-query-and-user-state.md) | A community field must not become a general account-selection mechanism |
| No listener may be opted in without their explicit action | Recorded decision in this ADR; [ADR-0014](0014-reporting-by-design.md) privacy boundary | Consent is self-service only and defaults to false |
| Membership must be efficient and must not duplicate Tracks | Recorded decision in this ADR | `EXISTS` semantics, not a joining query |
| Consent changes must invalidate stale evaluations | Recorded decision in this ADR; [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | A singleton privacy epoch invalidates affected sessions |
| Existing field spellings and semantics must not change | Recorded decision in this ADR | Registry metadata is additive; existing fields are untouched |
| Import must make the semantic change visible | Recorded decision in this ADR; [ADR-0023](0023-dynamic-playlist-interchange.md) | Preview warns and requires acknowledgement; the warning is kept in the receipt |
| Current-account-only fields must stay current-account-only | Recorded decision in this ADR | `preference.*` and `history.*` remain requester-scoped |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Use the requesting listener's rating for the Rated Songs definition | No new field; uses existing private data | Changes the definition's meaning from community to self | Rejected |
| Query every user's private rating | Faithful to the legacy expression | Exposes private rating facts the query architecture protects; creates an account-selection surface | Rejected |
| Expose `aggregate.rating_count` as drafted earlier | Simple numeric field | Was an illustrative proposal, not an accepted field, and a count is more disclosure than membership | Rejected |
| Add a Boolean `community.has_rating` gated by explicit opt-in | Preserves the definition's intent with minimal disclosure | Introduces a consent resource and a privacy epoch to invalidate stale evaluations | Selected (accepted 2026-12-05) |
| Add community consent to the playlist definition or an imported document | No separate resource | A definition could opt an account in, which the consent rule forbids | Rejected |

## 4. Decision

The accepted decision is:

1. Add one non-null Boolean MQL field: `community.has_rating`. It is true iff at
   least one active account that has explicitly opted into community playlist
   rating sharing has a current 1–5 rating for the canonical Track. Use `EXISTS`
   semantics, not a join that duplicates Tracks.
2. Add a separate current-account consent resource,
   `/api/v1/listener/community-sharing`, with `shareRatingsWithCommunity`,
   `revision` and `updatedAtMillis`. Missing consent is false. No other listener,
   administrator, imported preference document or playlist definition can opt an
   account in. Explicit authenticated self-service writes use the existing
   `listener.write` scope and browser CSRF contract.
3. Opt-in shares only the existence of rating participation for community
   playlist selection. The field exposes no account identifier, rating value,
   exact contributor count or play history. All authenticated listeners may query
   it. No admin bypass includes opted-out accounts.
4. Update consent and its revision atomically. In the same transaction, increment
   a singleton playlist privacy epoch when consent changes or account
   active/disabled status changes. Community-dependent evaluation pages recheck
   that epoch and reject stale sessions. Clearing a rating affects new
   evaluations; already evaluated membership remains a point-in-time fact until
   expiry unless consent is withdrawn.
5. Keep `preference.favorite`, `preference.rating` and `history` fields
   current-account-only. Add registry scope/cost/sort metadata without changing
   existing field spellings or their MQL semantics. `community` is not a general
   aggregation, account-selection or SQL escape hatch.
6. Convert the legacy `anyRating:>0` or equivalent approved SQL template to
   `community.has_rating = true`. Import preview must warn that contributors are
   now opt-in. Require acknowledgement of that specific semantic change before
   apply, and preserve the warning in the apply receipt.
7. Do not add imported C# cumulative play totals to qualified listening events.
   Top-played sorting in this implementation uses the existing
   `history.play_count` definition. Historical reconciliation remains governed by
   [ADR-0014](0014-reporting-by-design.md); it requires separate evidence rather
   than an implicit sum.

## 5. Rationale

Recorded rationale, from the context: the supplied C# Rated Songs definition
selects a Track when any user has rated it, the draft `anyRating` expression has no
Rust equivalent, using the requesting listener's rating changes the definition's
meaning, querying every private rating would expose facts the accepted query
architecture requires protecting, and the earlier `aggregate.rating_count`
spelling was an illustrative proposal rather than an accepted field or a promise
to expose counts.

Inferred from the recorded decision text: a Boolean membership field disclosing
only "at least one opted-in account rated this" preserves the legacy definition's
intent while disclosing strictly less than a count or a value; a separate consent
resource is the only place authority to opt in can live; and a privacy epoch is
what makes a frozen evaluation session react to a withdrawal instead of continuing
to serve stale community membership.

## 6. Binding architectural constraints and invariants

These constraints are binding for the accepted decision; implementation and qualification conditions remain mandatory.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0022-C01 | `community.has_rating` MUST be a non-null Boolean MQL field that is true iff at least one active opted-in account has a current 1–5 rating for the canonical Track, evaluated with `EXISTS` semantics that do not duplicate Tracks. | V01 |
| ADR-0022-C02 | Consent MUST live in a separate current-account resource with `shareRatingsWithCommunity`, `revision` and `updatedAtMillis`; missing consent MUST mean false. | V02 |
| ADR-0022-C03 | No other listener, administrator, imported preference document or playlist definition may opt an account in; self-service writes MUST use the existing `listener.write` scope and browser CSRF contract. | V03 |
| ADR-0022-C04 | The field MUST expose no account identifier, rating value, exact contributor count or play history; all authenticated listeners may query it, and no admin bypass may include opted-out accounts. | V04 |
| ADR-0022-C05 | Consent and its revision MUST update atomically, and the singleton playlist privacy epoch MUST increment in the same transaction when consent changes or account active/disabled status changes. | V05 |
| ADR-0022-C06 | Community-dependent evaluation pages MUST recheck the privacy epoch and reject stale sessions; a consent withdrawal MUST invalidate affected sessions. | V05 |
| ADR-0022-C07 | `preference.favorite`, `preference.rating` and `history` fields MUST remain current-account-only, and `community` MUST NOT become a general aggregation, account-selection or SQL escape hatch. | V04 |
| ADR-0022-C08 | Registry scope/cost/sort metadata MUST be added without changing existing field spellings or MQL semantics. | V06 |
| ADR-0022-C09 | Legacy `anyRating:>0` or equivalent approved SQL MUST convert to `community.has_rating = true`, with a preview warning about opt-in contributors, a required acknowledgement and the warning preserved in the apply receipt. | V07 |
| ADR-0022-C10 | Imported C# cumulative play totals MUST NOT be added to qualified listening events; top-played sorting MUST use the existing `history.play_count`; historical reconciliation remains with [ADR-0014](0014-reporting-by-design.md). | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- The C# Rated Songs definition has a faithful, deliberate conversion instead of a
  silent change of meaning.
- Disclosure is limited to participation existence, which is less than a count, a
  value or an identifier.
- Consent defaults to false and can only be granted by the account itself, so no
  existing listener is opted in by this decision.
- A privacy epoch makes withdrawal effective against already-materialized
  evaluation sessions.
- Existing field spellings and MQL semantics are untouched.

### Negative consequences and risks

- The three example playlists have exact documented conversions, while the
  community example has a deliberate, visible privacy difference from unrestricted
  legacy SQL. With no consenting contributors it is empty; the UI must explain that
  outcome. Consent is independent of owning or publishing a playlist.
- A field that can be empty by default may look broken to users unless the UI
  explains it.
- The privacy epoch adds a shared counter and a recheck on every community-dependent
  page.
- Importing a legacy definition requires an extra acknowledgement step.
- Historical reconciliation of cumulative play totals remains unresolved and must
  not be approximated by summing imported totals.

### Compatibility and product behavior

This is an accepted privacy choice; implementation remains separate, and acceptance is not evidence that any listener consented.
It is not evidence that all existing listeners consented. Definitions that use the
existing private fields keep their meaning; only the legacy community expression
changes, and the change is disclosed in preview and receipt. The conversion
intersects the accepted interchange decision in
[ADR-0023](0023-dynamic-playlist-interchange.md) and the evaluation rechecks in
[ADR-0021](0021-bounded-dynamic-playlist-evaluations.md). No anonymous share is
introduced.

## 8. Security, privacy and data integrity

This is primarily a privacy decision. The field is a derived Boolean that reveals
only participation existence; it must not expose an account identifier, a rating
value, an exact contributor count or play history. Consent is stored on the
current account and defaults to false, and no administrator or imported document
can grant it, which prevents a definition from opting listeners in. The privacy
epoch is incremented atomically with consent and account-status changes, so a
withdrawal reaches materialized evaluations instead of leaving them authorized.
Access to the field requires authentication; no admin bypass may include opted-out
accounts. Existing private fields remain requester-scoped, and `community` is
explicitly not a general aggregation or account-selection surface.

## 9. Performance, memory and operational implications

The field is designed for cost: `EXISTS` semantics avoid duplicating Tracks per
contributor, so a Track with many ratings does not multiply result rows. The
privacy epoch is a singleton counter, so its maintenance is a single row update in
the same transaction as the consent change. Community-dependent evaluation pages
add an epoch recheck, which is cheap relative to the ordered membership they
already recheck. No measurement is recorded, and the implementation plan defines
the performance budget tests. The main operational consideration is that the
field can legitimately return no matches, which is a product explanation matter
rather than a performance one.

## 10. Implementation, migration and recovery

The [plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) specifies
API/CLI/current-administrator consent controls and tests for A16 and A77.
Implementation must provide the registry field and metadata, the consent resource,
atomic consent and epoch updates, the recheck in community-dependent evaluation,
and the legacy conversion with warning and acknowledgement.

Migration of legacy definitions must go through preview and apply: the preview
warns that contributors are now opt-in, the apply requires acknowledgement, and
the receipt preserves the warning. Recovery of a withdrawn consent invalidates
affected sessions rather than retroactively editing a stored evaluation; already
evaluated membership remains a point-in-time fact until expiry unless consent is
withdrawn. No production import or release is authorized by this decision.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0022-C01 | Field evaluation over rated, unrated, opted-in and opted-out fixtures | True only when at least one active opted-in account has a current rating; result rows are not duplicated | Planned; acceptance A16 |
| V02 | ADR-0022-C02 | Consent resource read for an account that never opted in | Missing consent returns false with revision and timestamp semantics | Planned; acceptance A77 |
| V03 | ADR-0022-C03 | Attempt to opt in from another account, an admin path or an imported document; write without CSRF | Every attempt is refused; self-service writes require the existing scope and CSRF contract | Planned; acceptance A77 |
| V04 | ADR-0022-C04, C07 | Field inspection and cross-account query attempts | No identifier, value, exact count or play history is exposed; private fields stay requester-scoped; opted-out accounts are never included | Planned; acceptance A16, A77 |
| V05 | ADR-0022-C05, C06 | Change consent and account status while a community-dependent session is live | Consent and revision update atomically; epoch increments; stale sessions are rejected | Planned; acceptance A21 as referenced by the plan |
| V06 | ADR-0022-C08 | Registry diff review and existing-field query regression | Metadata is additive; existing field spellings and semantics are unchanged | Planned |
| V07 | ADR-0022-C09 | Import a legacy `anyRating` definition through preview and apply | Preview warns about opt-in contributors; apply requires acknowledgement and preserves the warning in the receipt | Planned |
| V08 | ADR-0022-C10 | Top-played sorting and imported-total attempt | Sorting uses `history.play_count`; imported cumulative totals are not added to qualified listening events | Planned; historical reconciliation remains with ADR-0014 |

Acceptance criteria recorded for this decision are A16 and A77. No test has been
executed for this decision; all checks are Planned.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Adds a community membership field and consent resource to the query model |
| Refines | [ADR-0014](0014-reporting-by-design.md) | Keeps historical listening reconciliation with the reporting record rather than summing imported totals |
| Related | [ADR-0005](0005-dynamic-playlist-management.md) | Admin UI decision (still Proposed) that would expose the current-account consent control |
| Related | [ADR-0011](0011-query-and-user-state.md) | Private query fields and requester-scoped evaluation |
| Related | [ADR-0014](0014-reporting-by-design.md) | Historical reconciliation and privacy boundary for listening facts |
| Related | [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) | Evaluation sessions that recheck the privacy epoch |
| Related | [ADR-0023](0023-dynamic-playlist-interchange.md) | Import conversion and receipt warning for the legacy expression |
| Requirement | [design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) | Consent controls, conversion rules and tests |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A16 and A77 |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Repository authoring in response to the owner's request for a complete phased implementation plan | Owner acceptance was outstanding at proposal time; the record authorized no runtime behavior at that point and is not evidence of listener consent |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, Proposed status preserved |
| 2026-12-05 | Accepted | Project owner | Owner instruction in session on 2026-12-05; decision substance reviewed and approved |

The decision was accepted on 2026-12-05. It authorizes the consent-based privacy model; it is not evidence that any existing listener consented, and implementation remains separate.

## 14. As-built reconstruction and outstanding decisions

This is an accepted decision record, not an as-built reconstruction, and it is not
evidence that any existing listener consented to sharing rating participation. It
depends on the accepted [ADR-0021](0021-bounded-dynamic-playlist-evaluations.md) and
interacts with the accepted [ADR-0023](0023-dynamic-playlist-interchange.md).

Outstanding items:

- UI explanation for the empty-result outcome when no listener has opted in.
- Historical reconciliation of C# cumulative play totals, which remains with
  [ADR-0014](0014-reporting-by-design.md) and requires separate evidence.
- The exact request shapes, error codes and tests remain in the implementation
  plan rather than in this record.
- No production import, release or migration of the owner's library is authorized.
