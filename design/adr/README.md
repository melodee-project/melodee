# Distribution architecture decision records

These records preserve rationale for distribution-level Melodee decisions:
repository shape, same-origin delivery, storage layout and consolidation.
Component-internal decisions belong in the owning component's `design/adr/`
directory (`api/`, `cli/`, `auth-ui/`), not here. The full agent-facing rules
for when an ADR is required, how records are numbered and which status
vocabulary is legal live in the root `AGENTS.md` ("Architecture decision
records") and are restated below.

## Index

| Record | Subject | Status |
|---|---|---|
| [0001](0001-distribution.md) | Single official distribution (four separate repositories) | Superseded by 0003; historical record only |
| [0002](0002-origin-and-storage.md) | Candidate same-origin edge and storage layout | **Proposed — open.** Requires an explicit owner decision to become Accepted; it is not current architecture guidance until then |
| [0003](0003-single-repository-consolidation.md) | Consolidate the four components into one repository | Accepted by the owner, 2026-12-01 |
| [0004](0004-automatic-ingest.md) | Automatic ingestion from reserved inbound drop directories | Accepted, 2026-08-10 (pre-consolidation decision date; the record was committed with the feature on 2026-12-03) |

## Rules

- **Read before developing.** Before implementing any change, read the
  governing ADRs in this directory, in the relevant component's `design/adr/`
  and in `api/design/DECISIONS.md`. Never implement against a decision an
  existing record supersedes or amends.
- **Create an ADR when** the change establishes or alters an architectural
  boundary, a contract-affecting or versioning choice, a storage, security or
  operations posture with lasting consequences, supersedes or amends an
  existing record, or changes direction on an accepted decision. Routine
  technical choices inside an accepted design do not require an ADR.
- **Routing.** Distribution-level decisions are recorded here. A component's
  internal decisions are recorded in that component's `design/adr/`; child
  records refine upstream records and never supersede them. Supersession
  happens in the directory that owns the upstream record, with an explicit
  link.
- **Numbering.** Use the next free number in the directory. Never reuse,
  duplicate or renumber a published record number silently; a rename must be
  announced in the component changelog and the directory index.
- **Status vocabulary.** Every record opens with a `Status:` line whose leading
  state is exactly one of:
  - `Proposed` — not yet chosen; may carry an explicit resolution path and an
    owner-decision requirement;
  - `Accepted` — chosen; record the date and, when applicable, the accepting
    authority ("accepted by the owner");
  - `Superseded` — replaced; record the date and a link to the successor.
  Qualifiers (for example "Accepted for implementation; independent security
  review pending") may follow the state but never replace it.
- **Required shape.** `# ADR NNNN — Title`, the `Status:` line (with
  `Supersedes:`/`Amends:`/`Refines:` links when applicable), then `Context`
  and `Decision` sections; `Consequences`, `Rationale` or security notes are
  optional. Update this index in the same change that adds or retires a
  record.
- **As-built records.** Where the original rationale is not on record, document
  the implementation as `As-built (reconstructed)`: cite the evidence relied
  on, mark inferred rationale as inference, never present it as owner intent,
  and keep the record `Proposed` until the owner confirms the description. The
  root `AGENTS.md` also obliges work touching an undocumented load-bearing
  area to record its findings in the same change (amend-on-contact).
