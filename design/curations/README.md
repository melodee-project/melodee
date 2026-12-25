# Melodee · Curations, Acclaim and Accolades

**Requirements package 1.0 · 24 December 2026 · Design for review**

Place the contents directly in `design/curations/`. The archive has no wrapper directory. Keep `mockups/` and `examples/` alongside the documents. All product behavior described here is a target. The approved visual direction is shown below. Scores, holdings and artwork in the image are illustrative.

![Curation detail in Operations Light with ranked Releases, completion and Wanted controls](mockups/curation-detail-light.png)

## Start with three questions

1. **Which four of the top ten are missing?** Open a Curation, select Top 10 and Missing. Preserve source ranks across all filters.
2. **What should I look for next?** Open Missing Releases across Curations. Export one row per distinct Release with Artist, Release, Year and CurationCount.
3. **Why is this Release so highly regarded?** Open Acclaim, choose Top 10, inspect a score, then follow a membership card to the original placement.

## Reading order

| Document | Use it to decide |
|---|---|
| [Product requirements](PRD.md) | User outcomes, vocabulary, priorities and boundaries |
| [Admin experience](UI.md) | Curation detail, Release cards, sorting, feedback and accessibility |
| [Reports](REPORTS.md) | Count definitions, acquisition priorities, visuals and export contracts |
| [Acclaim and Accolades](ACCLAIM.md) | Scoring, exclusions, rank, ties, evidence and calibration |
| [Import](IMPORT.md) | URL processing, file formats, review, refresh and portability |
| [Matching and collection](MATCHING.md) | Missing identity, ownership, preferences, rematching and correction |
| [Technical specification](SPEC.md) | Persistence, invariants, jobs, integration and publication |
| [API and CLI](API-CLI.md) | Proposed consumer contract and command behavior |
| [Operations](OPERATIONS.md) | Access, network boundaries, privacy, recovery and scale |
| [Delivery](IMPLEMENTATION.md) | Work sequence, repository constraints and decisions to ratify |
| [Acceptance](ACCEPTANCE.md) | Traceable scenarios, regression coverage and evidence |
| [Example data](examples/README.md) | Portable inputs, expected results and negative cases |
| [Agent implementation plan](AGENT-IMPLEMENTATION-PLAN.md) | End-to-end autonomous coding-agent blueprint (`S1`–`S9`, `CUR-01`–`CUR-15`, `T01`–`T25`), touchpoints and SQL/math spec |

Read the product outcomes first. The specialist documents define the detailed rules. Resolve discrepancies against [the repository's decisions](https://github.com/melodee-project/melodee/blob/main/design/ADR/README.md) before implementation. The image determines layout intent. Written rules govern data, accessibility and edge cases.

## Decision status

**Established direction.** Use Curation, Acclaim and Accolades. Start with Releases. Support direct URL import, reliable collection tracking, deduplicated missing exports, explorable reports, cross-Curation rankings and many ranked membership cards on Release detail. Preserve automatic ingestion and canonical identity. Deliver the approved Curation detail experience in the Admin UI.

**Proposed defaults.** Formula constants, tie handling, trust settings, ownership policy, visibility, retention, operational targets, route names and delivery slices are reviewable design choices. The [decision checklist](IMPLEMENTATION.md) calls them out. This package creates no accepted ADRs, API versions, migrations or application changes.

**Boundaries.** One Melodee repository, one API authority. Screens in this package concern the Admin UI. Independent listener clients can consume a separately authorized future read surface. Imported data is descriptive. Acquiring recordings remains the operator's choice.
