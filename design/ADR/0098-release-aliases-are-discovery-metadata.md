---
id: ADR-0098
title: "Release aliases are administrative discovery metadata"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - catalog
  - search
  - api
  - admin-ui
summary: "Administrators may give a Release scoped alternate names for native search; aliases never resolve, merge, rename or ingest identities."
date_recorded: "2026-12-19"
date_proposed: "2026-12-19"
date_accepted: "2026-12-19"
date_rejected: null
date_superseded: null
decision_authority: "Melodee repository owner (plan approval)"
decision_reference: "Owner approval of the 2026-12-19 plan for complete search totals and administrable Release aliases"
status_authority: "Melodee repository owner (plan approval)"
status_reference: "Plan approval in the 2026-12-19 session"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0007
related_adrs:
  - ADR-0016
  - ADR-0048
  - ADR-0058
  - ADR-0063
  - ADR-0086
legacy_ids: []
qualification: "Implementation and automated verification are tracked in the API changelog and pull request. Real-library qualification is not part of this decision."
---

# ADR 0098 — Release aliases are administrative discovery metadata

## 1. Context and problem statement

A canonical Release has one title. The same Release is also known by historical, translated, working or regional names, but the catalog has no place to retain those names without creating another Release. Artists already have scoped aliases, and listener search applies an explicit scope allowlist to them. Releases need the equivalent discovery capability without changing the identity rules that consolidate editions and Tracks.

Affected boundaries are the API (PostgreSQL schema, catalog operations, native search, deletion and merge), the Admin UI (Release curation), and the additive `/api/v1` contract. Compatibility-protocol search, ingestion, MQL and portable documents are outside the immediate behavior change.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Canonical Release identity remains authoritative | [ADR-0007](0007-canonical-catalog.md), [ADR-0058](0058-release-edition-folding.md) | An alias must never create, resolve or fold a Release |
| Aliases are alternate names, not relationships | [ADR-0063](0063-artist-relationships.md) | Keep aliases as strings owned by one canonical entity |
| Listener search uses explicit alias scopes | [ADR-0063](0063-artist-relationships.md) | Release search uses the same scope allowlist |
| Additive API change | [ADR-0016](0016-ecosystem-versioning.md) | New admin operations and response fields remain under `/api/v1` |
| Release merge and deletion must preserve integrity | [ADR-0048](0048-administrative-catalog-deletion.md), [ADR-0086](0086-standalone-release-merge.md) | Aliases follow a merge and are removed with their Release |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Store aliases in Release titles or create duplicate Releases | No new table | Changes identity, discography and listener state | Rejected |
| Reuse `artist_alias` with an owner-kind column | One physical table | Weakens the Artist model and existing constraints | Rejected |
| Use aliases for ingestion resolution and search | Automatic discovery | Can collapse distinct Releases using weak textual evidence | Rejected |
| Add a normalized scoped `release_alias` table used only for discovery | Preserves identity, supports curation, mirrors proven Artist alias safeguards | Requires lifecycle integration and search changes | Selected |

## 4. Decision

Add a normalized `release_alias` relation with a stable public id, Release ownership, display name, normalized search key, scope, creation time and uniqueness by `(Release, name key, scope)`. Administrators with `admin_catalog` can list, create, update and remove aliases through additive admin operations. Release detail exposes a bounded alias view.

Listener search in the native API matches canonical titles and aliases whose scope is in the explicit allowlist. Alias matches use the existing exact, prefix and substring ranking, and each Release contributes at most one result. Retired Releases remain excluded. Aliases shared by several Releases are valid and return all matching Releases.

Aliases are discovery metadata only. They do not change a canonical title, revision or field lock; do not participate in ingestion, edition folding, identity resolution or merge-preview equality; and are not created automatically. The Admin UI offers only searchable scopes for normal management. Release merge moves unique aliases to the survivor and drops exact scoped duplicates; Release deletion removes owned aliases.

## 5. Rationale

A separate relation keeps the canonical Release unchanged while allowing alternate names to be curated. Reusing the explicit scope allowlist prevents a future internal-only scope from unexpectedly entering listener search. Restricting aliases to discovery avoids the dangerous classes of error that follow from treating a name as identity evidence: merged Releases, changed discographies and rewritten ingestion matches.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0098-C01 | A Release alias MUST NOT create, resolve, redirect, rename, merge, retire or fold a Release or Track. | V01 |
| ADR-0098-C02 | Native listener search MUST match only allowlisted alias scopes and MUST return each matching Release at most once. | V02 |
| ADR-0098-C03 | Alias mutations MUST require the administrative catalog capability and MUST be audited. | V03 |
| ADR-0098-C04 | A Release merge MUST transfer unique aliases and drop scoped duplicates; Release deletion MUST remove its aliases. | V04 |
| ADR-0098-C05 | Aliases are not ingestion input or canonical identity evidence. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

Administrators gain a safe way to make a Release discoverable under another name. Search and management gain a new relation, contract operations and UI. The model can later support curated evidence without changing its identity rules.

### Negative consequences and risks

Search and management gain a new relation and lifecycle work. Alias names can be ambiguous across Releases; returning every matching Release is intentional and avoids false resolution. Export, import, compatibility protocols and automated matching do not gain alias semantics in this change. There is no background dependency.

### Compatibility and product behavior

Native `/api/v1/search` and Release detail gain additive response fields, and new admin operations are additive under `/api/v1`. Existing clients that ignore new fields retain their behavior. Search results can gain additional Releases through curated aliases, which is an authorized behavior change. Compatibility-protocol searches and ingestion behavior are unchanged.

## 8. Security, privacy and data integrity

Alias text is display metadata validated by the API and parameterized in storage. Authorization reuses the catalog administrative boundary. Audit records identify the Release and alias operation without storing unrelated content. Alias ownership is checked on every element mutation, so an alias identifier cannot address another Release's row.

## 9. Performance, memory and operational implications

Alias lookup uses a normalized-key and scope index. Search counts and pages use the same candidate definition and exact totals may traverse more rows than a bounded page, as required for correctness. The relation is additive and has no background worker or external dependency. Administrative lists are paginated; the public detail view is bounded.

## 10. Implementation, migration and recovery

Migration 0109 creates `release_alias`. Existing Releases begin with no aliases. The migration is forward-only like the rest of the repository and adds no binary data. Merge transfer and deletion cleanup are part of the owning operations, not a separate repair job. Recovery uses PostgreSQL backup and restore.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0098-C01, ADR-0098-C05 | Review ingestion and identity-resolution call sites; search/API integration test adds and removes an alias while canonical title and revision remain unchanged. | No identity or ingestion behavior changes. | Planned |
| V02 | ADR-0098-C02 | API search tests use allowlisted and excluded scopes, shared names across Releases and duplicate title/alias matches. | Only allowlisted matches appear; each Release counts once. | Planned |
| V03 | ADR-0098-C03 | Admin API tests cover authorized mutations, denied capability, invalid/duplicate input, alias ownership and audit records. | Authorization and audit behavior pass. | Planned |
| V04 | ADR-0098-C04 | Release merge and hard-delete tests verify alias transfer, duplicate collapse and cleanup. | No orphan aliases and the survivor is discoverable. | Planned |
| V05 | ADR-0098-C05 | Static review of correction, ingestion and edition-folding paths confirms they do not read `release_alias`. | Alias rows never affect matching or folding. | Planned |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0007](0007-canonical-catalog.md) | Adds alternate discovery names without changing canonical Release identity. |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | governs the additive API contract changes. |
| Related | [ADR-0048](0048-administrative-catalog-deletion.md) | governs alias removal on Release deletion. |
| Related | [ADR-0058](0058-release-edition-folding.md) | confirms aliases do not participate in identity folding. |
| Related | [ADR-0063](0063-artist-relationships.md) | supplies the explicit alias-scope allowlist pattern. |
| Related | [ADR-0086](0086-standalone-release-merge.md) | governs alias transfer on the surviving Release. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-19 | Proposed and accepted with the implementation plan | Melodee repository owner | Plan approval in the 2026-12-19 session for complete search totals and administrable Release aliases |

## 14. As-built reconstruction and outstanding decisions

This is a decision record, not an as-built reconstruction. Real-library behavior and compatibility-protocol alias discovery remain future work; neither changes the identity constraints above.
