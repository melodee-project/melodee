# Melodee architecture decision records

This directory is the single home for **all** ADRs in the repository.
Distribution-level records live at the top level; component records live under
`design/adr/<component>/`. Component `design/` trees never hold ADRs. The
agent-facing rules for when an ADR is required are defined in the root
`AGENTS.md` ("Architecture decision records") and restated below.

## Layout

| Location | Scope | Index |
|---|---|---|
| `design/adr/*.md` | Distribution-level decisions | this file |
| `design/adr/api/` | API component decisions | [api/README.md](api/README.md) |
| `design/adr/cli/` | CLI component decisions | [cli/README.md](cli/README.md) |
| `design/adr/auth-ui/` | Auth UI component decisions | [auth-ui/README.md](auth-ui/README.md) |

`admin-ui/` has no subdirectory yet; its decisions are recorded here at the top
level until a first component-specific record justifies `design/adr/admin-ui/`.

## Distribution records

| Record | Subject | Status |
|---|---|---|
| [0001](0001-distribution.md) | Single official distribution (four separate repositories) | Superseded by 0003; historical record only |
| [0002](0002-origin-and-storage.md) | Candidate same-origin edge and storage layout | **Proposed — open.** Requires an explicit owner decision to become Accepted; it is not current architecture guidance until then |
| [0003](0003-single-repository-consolidation.md) | Consolidate the four components into one repository | Accepted by the owner, 2026-12-01 |
| [0004](0004-automatic-ingest.md) | Automatic ingestion from reserved inbound drop directories | Accepted, 2026-08-10 (pre-consolidation decision date; the record was committed with the feature on 2026-12-03) |

## Rules

- **Read before developing.** Before implementing any change, read the
  governing ADR indices and records in this directory tree and in
  `api/design/DECISIONS.md`. Never implement against a decision an existing
  record supersedes or amends.
- **Create an ADR when** the change establishes or alters an architectural
  boundary, a contract-affecting or versioning choice, a storage, security or
  operations posture with lasting consequences, supersedes or amends an
  existing record, or changes direction on an accepted decision. Routine
  technical choices inside an accepted design do not require an ADR.
- **Routing.** Distribution-level decisions are recorded at the top level of
  this directory. A component's internal decisions are recorded under
  `design/adr/<component>/`. Child records refine upstream records and never
  supersede them; supersession happens where the upstream record lives, with an
  explicit link.
- **Numbering.** Use the next free number within the level (top level or a
  component subdirectory). Never reuse or silently renumber a record; a rename
  must be announced in the component changelog and the relevant index. Record
  numbers are scoped to their level: "API ADR 0004" means
  `design/adr/api/0004-native-authentication.md`, not a top-level record.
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
  optional. Update the relevant index in the same change that adds or retires a
  record.
- **As-built records.** Where the original rationale is not on record, document
  the implementation as `As-built (reconstructed)`: cite the evidence relied
  on, mark inferred rationale as inference, never present it as owner intent,
  and keep the record `Proposed` until the owner confirms the description. The
  root `AGENTS.md` also obliges work touching an undocumented load-bearing
  area to record its findings in the same change (amend-on-contact). Current
  as-built records: [API ADR 0012](api/0012-ingestion-pipeline-as-built.md)
  (ingestion) and [API ADR 0013](api/0013-mql-engine-as-built.md) (MQL).
