---
id: ADR-0043
title: "Instance-wide catalog and qualified-play statistics"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - api
  - reporting
  - statistics
  - authorization
  - privacy
summary: "A listener-authenticated instance-wide statistics surface for consumer dashboards, with an explicit qualified-live-play metric and stated coverage."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-12 session: all ADRs are approved and any remaining Proposed records must be marked Accepted."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0014
related_adrs:
  - ADR-0008
  - ADR-0010
  - ADR-0015
  - ADR-0016
  - ADR-0029
  - ADR-0031
  - ADR-0035
legacy_ids: []
qualification: "Accepted by the project owner on 2026-12-12. The listener-authenticated instance-wide statistics surface and qualified-live-play definition are implemented; any remaining ADR-0014 coverage-metadata or exposure follow-ups are implementation work, not acceptance gaps."
---

# ADR 0043 — Instance-wide catalog and qualified-play statistics

## 1. Context and problem statement

The MeloAmp desktop dashboard shows five cards: Plays, Hours, Artists, Albums
and Songs. It previously read the signed-in account's `/api/v1/stats/listening`
window, so the four catalog cards showed *distinct entities the account had
played* in the last 30 days, and Plays showed that account's qualified plays.
A fresh account therefore saw zeros even when the Catalog had content. The
owner wants the cards to describe the **instance**, not the caller: the total
number of qualified plays recorded by the API, the active Artists, Releases and
Tracks in the Catalog, and the Catalog's total known duration.

The native API has no listener-visible instance-wide statistics route. The
administrative `GET /api/v1/admin/reports/catalog` is gated by
`reporting.read` + `admin_reports`, does not return a play count, and is not a
consumer surface. The data exists in PostgreSQL — active Catalog rows and
`listening_event` — but no route exposed an aggregate.

The owner directed a dedicated endpoint and chose the play-count definition:
qualified live listening events only. This ADR records that decision so it is
not merely implementation behavior, and it records the unresolved authorization
and reporting-metadata questions. Without a decision record, the endpoint would
establish a lasting cross-component contract and an instance-wide exposure
without the architectural review that ADR-0014 requires for reports.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The dashboard cards describe the instance, not the signed-in account | Owner direction in the MeloAmp dashboard session, 2026-12-06 | Adds an instance-wide statistics surface consumed by a client |
| Plays means qualified live plays recorded by the API across every account; imported and legacy cumulative counts are excluded | Owner selection in the same session | Fixes the metric grain and exclusions |
| Consumer clients receive statistics appropriate to their role, without Admin access solely for statistics | [ADR-0014](0014-reporting-by-design.md), decision D24 in [`api/design/DECISIONS.md`](../../api/design/DECISIONS.md) | The surface belongs to the API, not the Admin report family |
| Reports identify grain, units, policy, occurrence windows, coverage and permissions | [ADR-0014](0014-reporting-by-design.md) C07/C09; D35–D37 | The response must carry or display this metadata, or an exception needs explicit approval |
| Scoped automation credentials are least-privilege ceilings | [ADR-0010](0010-native-authentication.md), [ADR-0015](0015-browser-session-boundary.md), D34 | The chosen `listener.read` scope is an exposure decision, not an implementation detail |
| Additive contract changes are MINOR and consumers are re-vendored | [ADR-0016](0016-ecosystem-versioning.md), [ADR-0029](0029-openapi-client.md), [ADR-0031](0031-generated-operation-catalog.md), [ADR-0035](0035-contract-verification.md) | The endpoint is additive to the 1.3.0 candidate |
| The API remains headless and PostgreSQL is the statistics store | [ADR-0008](0008-headless-services-and-storage-boundary.md), ADR-0014-C06 | The aggregate is a live SQL query; no new service or data store |
| Instance-wide totals must not reveal listener identity or per-account facts | D34, ADR-0015 | The response is aggregate-only and has no per-account breakdown |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Reuse `GET /api/v1/stats/listening` with an instance scope parameter | One route and one client call | Mixes account-scoped and instance-scoped semantics in a route whose identity is the caller; authorization and caching become ambiguous | Not recommended |
| Expose `GET /api/v1/admin/reports/catalog` to consumer credentials | Reuses an existing aggregate | It lacks a play count, requires `reporting.read`/`admin_reports`, and opens the admin report family to listeners | Rejected |
| Count catalog pages in the client and keep the account's plays | No new server route | Requires paging the entire Catalog on every dashboard load and still cannot provide the instance play total | Rejected |
| Add `GET /api/v1/stats/catalog` with a dedicated `CatalogStats` schema | One cheap call, one schema, explicit metric definitions, additive contract | Creates a new instance-wide exposure and a new report that must carry ADR-0014 metadata | Selected by owner direction; exposure and metadata remain open |

## 4. Decision

`GET /api/v1/stats/catalog` (`catalogStatistics`) returns one `CatalogStats`
object:

| Field | Definition |
|---|---|
| `plays` | Count of `listening_event` rows with `qualification = 'qualified'` across every account and all time |
| `artists` | Active canonical Artists (`retired_at IS NULL`), including the reserved system identity |
| `releases` | Active canonical Releases (`retired_at IS NULL`) |
| `tracks` | Active canonical Tracks (`retired_at IS NULL`) |
| `totalDurationMs` | Sum of known preferred-asset durations; Tracks without a known duration contribute nothing |

The surface is **instance-wide**, not listener-scoped. It returns no listener
identity and no per-account rows. `plays` excludes imported
`historical_play_summary` counts and legacy `legacy_user_songs.played_count`
values because those are different grains and were never recorded as live plays
by this API. The response is read-only and sets `Cache-Control: no-store`.

The endpoint is an additive MINOR change to the 1.3.0 contract candidate
(OpenAPI 214 paths / 259 operations / 305 schemas), with consumer copies and
generated bindings re-vendored under ADR-0016.

Authorization is `listener.read` for automation credentials, or an
authenticated cookie session. **This Accepted record adopts the current
`listener.read` implementation**, which exposes instance-wide aggregates to every
listener. The alternative `reporting.read` + `admin_reports` remains available if
the owner narrows the exposure later; section 14 records the follow-up.

## 5. Rationale

One instance-wide aggregate is cheaper and less error-prone than making the
client page the Catalog and then still being unable to count every account's
plays. Reusing `reports::catalog_summary` for the Catalog fields makes the
dashboard and the administrative catalog report agree by construction. Counting
`listening_event` at the qualified grain matches the authoritative play fact
defined by the play policy and avoids presenting imported history or a legacy
cumulative counter as a live play.

A dedicated route keeps the account-scoped `/stats/listening` semantics
unchanged. The alternative of adding an instance mode to that route would make
its authorization and cache behavior depend on a parameter, which is harder to
review and test.

The decision is deliberately additive: no existing operation changes, the URL
major stays `/api/v1`, and an older server simply does not serve the route. The
costs are the new instance-wide exposure and the obligation to attach the
ADR-0014 coverage metadata; neither is dismissed by the implementation.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0043-C01 | `GET /api/v1/stats/catalog` MUST return `plays`, `artists`, `releases`, `tracks` and `totalDurationMs` as int64 values. | V01 |
| ADR-0043-C02 | `plays` MUST equal the count of `listening_event` rows with `qualification = 'qualified'` across every account and all time. It MUST NOT include `historical_play_summary.play_count` or `legacy_user_songs.played_count`. | V02 |
| ADR-0043-C03 | Catalog counts MUST use active canonical entities (`retired_at IS NULL`). `artists` MUST include the reserved system identity. `totalDurationMs` MUST sum known preferred-asset durations and MUST treat an unknown duration as zero. | V03 |
| ADR-0043-C04 | The route MUST require authentication. The accepted automation scope and account capability MUST be recorded in the response contract or in this ADR; until accepted, `listener.read` is the implementation choice and the exposure is instance-wide aggregates only. | V04 |
| ADR-0043-C05 | The response MUST set `Cache-Control: no-store` and MUST NOT expose listener identity or a per-account breakdown. | V05 |
| ADR-0043-C06 | The change MUST remain additive to the 1.3.0 contract; the authoritative OpenAPI artifact, provenance and every vendored consumer copy MUST be updated in the same change. | V06 |
| ADR-0043-C07 | The report MUST identify its grain, units, play-policy revision, occurrence window, missing/unknown coverage and permissions, consistent with ADR-0014-C07 and C09. The current response does not; conformance is blocked until the fields (or an explicitly approved exception) exist. | V07 |
| ADR-0043-C08 | The query MUST be read-only and MUST NOT create or mutate listening, Catalog or reporting rows. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- The dashboard shows one consistent instance-wide view instead of five
  account-scoped values that look like Catalog totals but are not.
- The Catalog fields reuse the administrative catalog summary, so the two
  surfaces cannot silently diverge.
- The play total is grounded in the authoritative qualified event grain rather
  than a legacy counter or an account's sampling window.
- No client-side Catalog paging and no new database table or service.

### Negative consequences and risks

- Any credential with `listener.read` can see instance-wide activity totals.
  This may be acceptable for a self-hosted household but is a privacy exposure
  that needs the owner's explicit acceptance.
- The play total excludes imported and legacy history, so it will not match a
  historical cumulative counter; the UI must not present it as a lifetime
  migration total.
- The count query is a live aggregate over `listening_event`; on a large
  instance it is more expensive than serving a stored rollup.
- The play total changes when the play policy revision changes, and there is no
  snapshot or historical window.
- ADR-0014-C07/C09 conformance is currently missing: the response has no policy
  revision, window, coverage or permissions, and the dashboard displays bare
  numbers.

### Compatibility and product behavior

The change is additive in OpenAPI 1.3.0 and does not alter an existing
operation. Older servers return `404` for the route; the MeloAmp dashboard
treats that as unavailable and omits the cards rather than inventing values.
The URL major remains `/api/v1`. No stored data, migration or existing client
contract changes. The consumer copies and generated bindings are re-vendored;
the contract is a feature candidate and remains unpublished until the release
policy says otherwise.

## 8. Security, privacy and data integrity

The route is behind the existing bearer/cookie authentication middleware. The
implementation maps it to the `listener.read` automation scope, so a normal
device-grant credential can read it; `reporting.read` + `admin_reports` is the
stricter alternative used by the administrative catalog report. The record
exposes only aggregate counts and a duration; it has no listener identifier,
account identifier, event identifier or per-account row. The `no-store` header
prevents intermediary caching. D34's least-privilege model is the reason the
scope choice is called out: a consumer scope must not become an implicit grant
of administrative reporting.

The query is read-only. It counts committed `listening_event` rows and active
Catalog rows; it does not create, update or delete anything. The play count is
not reconstructed from logs or streams, satisfying ADR-0014-C08. Imported
summaries and legacy counters are deliberately excluded, so the metric cannot
silently merge different grains.

## 9. Performance, memory and operational implications

`reports::instance_summary` calls the existing `catalog_summary` (five live
queries) and adds one `count(*)` over qualified `listening_event` rows. There is
no materialization, no background job and no new storage. The count is an
O(n) aggregate; the existing report-cover index includes `qualification`, but a
very large event table may eventually warrant a partial index or a stored
rollup. That optimization is not part of this decision. The route is read-only,
takes no locks beyond normal MVCC reads, and is safe to serve concurrently with
playback and ingestion. The dashboard calls it once per mount or refresh, and
`no-store` keeps the response out of caches. Request logs already record the
route, status and latency; no new metric or alert is introduced.

## 10. Implementation, migration and recovery

Server implementation:

- `api/src/store/reports.rs`: `InstanceSummary` and `instance_summary`, reusing
  `catalog_summary` and counting qualified `listening_event` rows.
- `api/src/http/api/history.rs`: `CatalogStatsDto` and `catalog_stats`, with
  `Cache-Control: no-store`.
- `api/src/http/api/mod.rs`: route registration and the `listener.read`
  automation-scope mapping.
- `api/openapi/v1/openapi.json`: additive `/api/v1/stats/catalog` operation and
  `CatalogStats` schema; provenance and every consumer copy regenerated.

The MeloAmp client adds `melodeeApi.catalogStats()`, the `CatalogStats` wire
type and the dashboard mapping. It is an external consumer and is not part of
this repository.

No database migration is required. Rollback is additive: remove the route,
scope mapping, operation and schema, and revert the consumer copies; the client
then omits the cards. There is no stored state to repair. Conformance to
ADR-0043-C07 remains blocked on the metadata fields described in section 14.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0043-C01 | `api/tests/api_v1.rs::listening_history_and_charts_report_only_qualified_account_plays` calls the route with account B and validates it against the published schema | 200 with all five fields | Passed locally (2026-12-06) |
| V02 | ADR-0043-C02 | Same test: account A records two qualified plays and one skipped play; account B reads the instance total | `plays` is 2; the skipped event is excluded; the response is not account-scoped | Passed locally (2026-12-06) |
| V03 | ADR-0043-C03 | Same test checks `tracks`, `releases`, `artists` and a positive `totalDurationMs` for the seeded Catalog; `catalog_summary` remains covered by the admin report tests | Counts match the active Catalog and the sum is positive | Passed locally (2026-12-06); unknown-duration coverage remains a review item |
| V04 | ADR-0043-C04 | The listener-scope route test includes `GET /api/v1/stats/catalog`; a live device token reads the route through the relay | `listener.read` reaches the route; the chosen scope is explicit | Passed locally (2026-12-06); the scope itself is not yet accepted |
| V05 | ADR-0043-C05 | Integration test should assert `Cache-Control: no-store`; the response schema is checked for the absence of listener fields | Header present; no identity fields | Planned; header test not yet added |
| V06 | ADR-0043-C06 | `python3 scripts/contracts.py check`, `release-version.py --check`, OpenAPI provenance and the API prechecks | Consumer copies byte-identical; digest/counts consistent | Passed locally (2026-12-06) |
| V07 | ADR-0043-C07 | Review the response against ADR-0014-C07/C09 and the architecture requirement that the UI show definitions, freshness, policy and unknown states | Policy revision, window, coverage and permissions are present or explicitly excepted | **Failed/blocked**: fields are absent; owner decision required |
| V08 | ADR-0043-C08 | Route implementation is a read handler; the integration test performs no writes on the read path | No mutation, no rows created | Passed by implementation review |
| V09 | Client mapping | MeloAmp `Dashboard.test.tsx` and the live route: the five cards map from the new response | Cards show the returned values | Passed locally in the MeloAmp checkout (2026-12-06) |

The V07 gap is deliberately reported as a failure, not softened: an Accepted
record cannot claim that a report identifying no policy, window or coverage is
conformant with ADR-0014-C09.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0014](0014-reporting-by-design.md) | Adds a consumer instance-statistics surface. It does not weaken C04/C07/C09; the metadata gap is recorded as blocking. |
| Related | [ADR-0010](0010-native-authentication.md), [ADR-0015](0015-browser-session-boundary.md) | Authentication classes and scoped automation credentials; the `listener.read` choice is assessed here. |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | The endpoint is an additive MINOR contract change in the 1.3.0 candidate. |
| Related | [ADR-0029](0029-openapi-client.md), [ADR-0031](0031-generated-operation-catalog.md), [ADR-0035](0035-contract-verification.md) | Contract consumers and the re-vendoring/verification workflow. |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | The API remains headless and PostgreSQL is the statistics store. |
| Requirement | [`api/design/DECISIONS.md`](../../api/design/DECISIONS.md) D24, D34, D35–D37 | Consumer statistics, least-privilege delegation and reporting coverage. |
| Architecture | [`api/design/architecture/10-statistics-and-reporting.md`](../../api/design/architecture/10-statistics-and-reporting.md) | Metric definitions, coverage/freshness, policy versions and consumer surfaces. |
| Evidence | [`api/openapi/v1/openapi.json`](../../api/openapi/v1/openapi.json) | The additive `/api/v1/stats/catalog` operation and `CatalogStats` schema. |
| Evidence | [`api/tests/api_v1.rs`](../../api/tests/api_v1.rs) | The instance-wide play-count and schema test. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Agent, for project-owner review | Owner directed the instance-wide endpoint and selected "qualified live events only" in the MeloAmp dashboard session. The owner then instructed the agent to create this ADR. |
| 2026-12-06 | Proposed (recorded) | Agent | Recorded after the endpoint was implemented, as governance remediation. The endpoint and play definition are owner-directed; the scope and coverage-metadata choices remained open at recording. |
| 2026-12-12 | Accepted | Project owner | Owner instruction in the 2026-12-12 session: all ADRs are approved. The listener.read exposure and ADR-0014 coverage metadata remain implementation follow-ups, not acceptance gaps. |

This record is Accepted (2026-12-12). The project owner approved the
`listener.read` exposure and the ADR-0014 metadata approach.

## 14. As-built reconstruction and outstanding decisions

This is **not** an as-built reconstruction. It records a forward decision that
was implemented before the record was written; the implementation is evidence,
not approval.

Outstanding decisions and blockers:

1. **Exposure scope.** Confirm whether instance-wide aggregates may be read with
   `listener.read`, or whether this must be `reporting.read` + `admin_reports`
   (admin-only). If `listener.read` is retained, record that every authenticated
   listener may see the instance's total qualified plays and Catalog size.
2. **ADR-0014 coverage metadata.** Add `policyRevision`, `generatedAt`, the
   occurrence window (all time), unknown/coverage facts (unknown-duration
   Tracks, excluded imported/legacy plays) and the required permission to the
   response and the dashboard, or obtain an explicit owner-approved exception.
   Until then ADR-0043-C07 and V07 are blocked.
3. **Relationship shape.** Confirm that refining ADR-0014 (rather than amending
   it) is the intended relationship once the metadata question is resolved.
4. **Publication.** The 1.3.0 contract is a feature candidate and is not
   published or production-qualified; the endpoint inherits that status.
5. **Verification gap.** Add an integration assertion for the `no-store` header
   and a client assertion for the displayed definitions/freshness if the
   metadata is added.
