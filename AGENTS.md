# Melodee engineering instructions

One product. One repository. One authoritative API contract. One integrated
acceptance process. This file applies to the whole repository; a component
`AGENTS.md` adds rules for that component and takes precedence inside it.

## Repository and components

`melodee-project/melodee` is the single source repository for the product and its
distribution:

| Path | Component | Versioning |
| --- | --- | --- |
| `api/` | Rust API: catalog, ingestion, storage, jobs, authentication, OpenAPI contract | SemVer |
| `admin-ui/` | React administration and operations UI | CalVer |
| `auth-ui/` | React sign-in, recovery, bootstrap and account UI | CalVer |
| `cli/` | Rust command-line client (API-only, on demand) | CalVer |
| `website/` | Docusaurus presentation and publishing | not versioned |
| `docs/`, `design/`, `graphics/`, `config/`, `scripts/`, `tests/` | Distribution documentation, engineering design, branding, deployment configuration and tooling | — |

A monorepo is not a monolithic runtime. The API, both browser applications and
the CLI are independently buildable container images behind one nginx HTTPS
gateway. Do not create an all-in-one image, add Kubernetes, a second database, a
message broker, an external identity service, a new workspace manager or new
shared packages unless a real shared-code need forces it.

Android/Android Auto (`melodee-android-app`), MeloAmp (`meloamp`) and the legacy
C# implementation (`melodee-net`) remain independent repositories. Do not modify
them from this repository.

## Boundaries that do not move

- The API is authoritative for authentication, authorization, sessions,
  catalog state, storage, ingestion, listener state and API contracts. Browser
  applications and the CLI are API consumers; they never touch PostgreSQL or
  media storage directly.
- Same-origin HTTPS. Never disable TLS, strip origin headers, expose the
  database, seed test credentials on a real system or bypass server-side
  authorization.
- The Admin UI renders no shell, navigation or protected read before the API
  confirms a browser session and administrative authorization. Anonymous
  visitors are redirected to the Auth UI with a validated same-origin `/admin/…`
  continuation. Auth UI is the only place that handles credentials, bootstrap
  challenges and sign-in methods.
- Never store binary objects in the database. Media lives in storage volumes
  behind the storage boundary.
- Use Track, not Song, in domain-facing terminology. Use approved Melodee
  branding from `graphics/`.

## Contract authority

`api/openapi/v1/openapi.json` is the only authoritative OpenAPI artifact. The
Admin UI, Auth UI and CLI keep byte-identical vendored copies so their container
builds stay self-contained.

```sh
make contracts          # re-vendor the authoritative artifact into consumers
make contracts-check    # fail on drift
make versions           # product/component version consistency
```

A contract change must update the API artifact, re-vendor the copies, regenerate
consumer bindings and land in one commit. Never edit a vendored copy or a
generated binding by hand. Never change wire behaviour by accident: publication
and compatibility claims need the API component's release process.

**API contract compatibility (ADR-0016).** PATCH is a backward-compatible
correction, MINOR a backward-compatible addition, and MAJOR a breaking change.
Breaking means a removed operation, an incompatible schema change, or
incompatible authentication/authorization semantics; it requires a new URL major
(`/api/v2`). Never remove or redefine a published `/api/v1` operation. Every
contract change must re-vendor, regenerate bindings and cite its ADR; use the
[compatibility table](api/docs/contract-compatibility.md) for the classification.

## Versions and tags

The root `VERSION` is the product SemVer version; `versions.lock.json` records the
distribution status and each component's source version. Root release tags are
`v<SemVer>`; component tags use `<component>-v<version>`. A root tag is a source
baseline, not a publication or a production qualification: it must not publish
component images or create an application release.

## Changelogs

Changelog entries are part of the change, not a release follow-up. A change
that is not reflected in the changelogs is incomplete, whatever the gates say.

| Changelog | Covers |
| --- | --- |
| `CHANGELOG.md` (root) | Product-level release notes for the whole distribution, including every user-visible change in `api/`, `admin-ui/`, `auth-ui/` and `cli/` |
| `api/CHANGELOG.md` | API detail: contract, endpoint, behaviour, migration and compatibility changes |
| `cli/CHANGELOG.md` | CLI surface: commands, flags, output and behaviour changes |

- Any change that alters user-visible behaviour, the API contract, a CLI
  command or output, a deployment or operational workflow, or removes a
  documented limitation must add an entry under the `Unreleased` heading
  (`## [Unreleased]` in the root file) of every applicable changelog **in the
  same change**. This includes bug fixes and small behavioural tweaks, not
  only features.
- `admin-ui/` and `auth-ui/` have no dedicated changelog: their user-visible
  changes are recorded in the root `CHANGELOG.md` only.
- Write entries for users and operators, Keep a Changelog style
  (`Added`/`Changed`/`Fixed`/...), and cite the governing ADR or decision ID
  where the change implements one.
- Never invent version numbers, never move `Unreleased` entries into a dated
  section and never edit a released section. Version bumps and section dating
  belong to the release process only (ADR-0016, ADR-0045).
- A purely internal change (refactor, tests, CI, tooling, documentation
  correction with no behavioural effect) may skip changelog entries, but the
  work report must then state explicitly: "No changelog impact: <reason>".
- Every work report must list the changelog files updated and summarise the
  entries added. A completion claim without this is incomplete.

## Commands

```sh
make check            # local quality gate: distribution checks + every component gate
                      # (the API gate runs under its disposable-DB harness when initdb or
                      #  MELODEE_TEST_DATABASE_URL is available; otherwise the database suites
                      #  report coverage gaps and the root gate prints a coverage rollup)
make check-ci         # strict aggregate gate: forwards --ci and fails on any component
                      #  coverage gap; requires docker compose and nginx. Hosted CI runs the
                      #  per-component workflows (with services) plus the distribution checks
make check-fast       # iteration only; never the completion gate
make test             # distribution unit tests
make contracts-check  # contract drift
make versions         # version consistency

./scripts/dev up       # build the four components from this repository and start the stack
./scripts/dev verify   # end-to-end verification against the running stack
./scripts/dev status
./scripts/dev rebuild api|admin-ui|auth-ui|cli
./scripts/dev stop
./scripts/dev start
```

Component gates can be run directly: `make -C api prechecks`,
`python3 admin-ui/scripts/do-prechecks.py`, `npm --prefix auth-ui run gate`,
`python3 cli/scripts/do-prechecks.py`.

## Work discipline

- Inspect real source, tests, contracts and status before changing anything. Do
  not assume a documented state matches the tree.
- **Create the work branch before the first edit, not before the first commit.**
  Editing files while checked out on `main` leaves uncommitted work on the protected
  branch even when nothing is committed. `main` receives changes only through a
  reviewed pull request; if you find yourself editing on `main`, move the work to a
  branch immediately (`git switch -c <branch>` carries the working tree).
- **Use the branch you are already on; do not invent a personal prefix.** A coding
  harness or worktree may have checked out a dedicated branch (for example
  `dsh-<id>`). That branch IS the work branch: switch to it, commit there, and do not
  create a second branch just to match a naming style. Only when starting from
  `main` do you create a branch; use a descriptive kebab-case name
  (`fix/cue-splitting`, `docs/branch-convention`) or `<initials>-<date>-<nn>` with
  the author's own initials. `sph.YYYY-MM-DD.NN` is one maintainer's personal
  convention and is not a repository rule. Never commit directly on `main`.
- **Back up the production database before any production database change.**
  Every operation that modifies the production database — row changes, bulk
  deletes, schema changes, migrations, or running any tool that will do so — MUST
  be preceded, in the same session, by a full production database backup that has
  been verified as a readable archive. Use the sanctioned helper
  (`python3 scripts/system.py db-backup`) and confirm the dump with
  `pg_restore -l` before touching data. Never rely on an older backup taken for a
  different operation, and never batch several undisclosed changes behind one
  dump. Record the dump path in the work report.
- Before implementing any change, read the authoritative ADR policy
  [design/ADR/README.md](design/ADR/README.md), the complete index, the applicable
  records and `api/design/DECISIONS.md`. Never implement against a decision an
  existing record supersedes or amends, and name the governing records in the work
  report. The policy in the README and
  [0000-template.md](design/ADR/0000-template.md) is mandatory.
- Preserve working functionality. Report completed scope, changed files,
  commands, literal results, remaining defects and next steps. Do not claim a
  test passed if it did not run.
- Update the changelogs in the same change as the code. Any change with
  user-visible, contract, CLI or operational effect must add an entry under
  the `Unreleased` section of every applicable changelog, or the work report
  must explicitly state why no changelog impact applies. See
  [Changelogs](#changelogs).
- Do not suppress warnings, vulnerabilities, skipped checks or failures to make
  a gate green. A local partial gate is not runtime or release qualification.
- Keep `design/STATUS.md` truthful. Existing independent-review defects are
  tracked in the private remediation backlog; do not mark them fixed because the
  source repositories were consolidated.
- Use disposable resources with a unique project, database, storage and port
  namespace and synthetic media. Never touch the owner's real music library,
  NAS, legacy installation or existing development volumes.
- Never commit secrets, private keys, certificates, credentials, environment
  files with secrets, browser profiles, database dumps, media, build caches or
  private security-review material.
- Do not publish packages, push images, change GitHub settings, Pages, DNS or
  the custom domain, or create releases/tags unless the owner explicitly asks.

## Architecture decision records

ADRs are mandatory, not optional documentation. **This section inherits and does
not weaken** the authoritative policy in [design/ADR/README.md](design/ADR/README.md)
and the mandatory record format in
[design/ADR/0000-template.md](design/ADR/0000-template.md). Read both before
authoring, changing or migrating a record.

**Canonical layout.** `design/ADR/` (uppercase, case-sensitive) is the single,
flat repository of **all** ADRs for the whole monorepo. Every record is a direct
Markdown child of that directory. Subdirectories, symlinks, component ADR
directories and lowercase `design/adr/` are prohibited. Scope, affected
components, categories and relationships live in ADR metadata, never in
filesystem paths. `README.md` is the policy and the complete index;
`0000-template.md` is the template and is not a decision. Identifier `0000` is
reserved permanently.

**Read before developing.** Before starting any implementation, read
`design/ADR/README.md`, the complete numeric index and every applicable record
(including supersession and refinement relationships), plus
`api/design/DECISIONS.md`. If a change touches a governed area (catalog identity,
storage, auth, sessions, contracts, versioning, ingestion, reporting or another
architectural boundary), the governing records are part of the design input, and
the work report must reference them.

**Create an ADR when** the work establishes, changes or supersedes a
consequential architectural decision, including architecture, product behavior,
data and storage, APIs and clients, security and privacy, background processing,
performance and reliability, deployment and operations, significant dependencies,
UI architecture, governance, or decision history. An ADR is normally not required
for a routine bug fix that restores approved behavior, implementation of an
Accepted ADR, a localized refactor, ordinary test additions, documentation
corrections, minor presentation changes or routine dependency updates that
introduce no consequential decision. A code change touching a governed area
requires an impact assessment, not necessarily a new ADR.

**Mandatory workflow.** Before implementation, record a brief architectural
impact assessment in the task plan or the repository pull-request template's
"Architectural impact assessment" section: affected components and boundaries,
applicable ADR IDs and requirements reviewed, whether a new or changed decision is
`none`, `new`, `superseding` or `uncertain`, whether a new ADR is required and why,
conflicts or unresolved decisions, approval status and planned verification. If an
ADR is required, create it from the template, allocate the next global ID, update
the index in the same change and present the decision before implementing the
changed architecture. Only the project owner or an expressly delegated authority may
accept, reject or authorize supersession; an agent may author `Proposed` records
but must not accept one on the owner's behalf. A direct owner instruction
selecting the architectural direction is sufficient approval for that precise
decision; record its provenance. A general instruction to implement, fix
everything or work unattended does not delegate architectural authority.

**Numbering and shape.** Use one global sequence of four-digit, zero-padded IDs
beginning at `0001`; use the next integer after the highest allocated ID,
considering retired IDs and historical reservations. Never reuse an ID after
rejection or supersession, never fill an old gap and never restart numbering per
component. Use `NNNN-short-kebab-case-title.md`; the heading is
`# ADR NNNN — Title` and the metadata ID is `ADR-NNNN`. Preserve an established
identity and filename after acceptance, rejection or supersession; an approved
migration must preserve the old-to-new mapping. YAML front matter is the canonical
metadata; do not add a separate handwritten status line. All template body
sections must be present. Status values are exactly `Proposed`, `Accepted`,
`Rejected` and `Superseded`, and only the owner authorizes lifecycle transitions.

**As-built and reconstructed records.** When the original rationale for an
established decision is not on record, do not invent it. Use
`record_kind: as-built`, cite the code, commits, tests, configuration or previous
records relied on, distinguish observed behavior from inferred rationale and
label unknowns explicitly. Keep a reconstructed decision `Proposed` until the
owner confirms it. Do not infer owner approval from passing tests or code on
`main`.

**Amend-on-contact.** Work that touches a load-bearing area with no governing
record must record what its investigation established in the same change: an
as-built record when the original decision rationale is not on record, or an
`api/design/DECISIONS.md` entry for an API decision that is still open. Do not
silently rely on, or silently change, undocumented behavior.

**Index and references.** Maintain the single `design/ADR/README.md` index in the
same change as any new or changed record. Every real ADR appears exactly once,
ordered numerically, with ID, title, status, scope/components and a short
qualification. Never create a component index or a parallel numbering sequence.
Historical component-qualified IDs are aliases only; use canonical IDs in active
references.

**Validation is mandatory.** The repository gate runs
`python3 scripts/adr.py check`; CI also checks the target baseline for historical
integrity, including decision prose and lifecycle/approval/relationship metadata.
A validator failure blocks completion. Do not bypass, weaken or silently allowlist
a finding. A substantive post-migration change to an established record requires a
reviewed entry in `design/evidence/adr-governance/authorizations.json` that names
the ADR, the exact baseline and current file hashes, the authorizing authority and
a durable authorization reference. Governance, validator and allowlist changes
require the same review as any other architectural change. Tracked legacy
exceptions are listed in
`design/evidence/adr-migration/legacy-exceptions.json`; they are restricted to the
fixed migration set and may not be extended to new records. Automated checks
establish structure and consistency, not the semantic correctness of a decision or
the authenticity of an approval; owner and independent review remain required.

## Documentation

- `docs/` is user-facing; `design/` is engineering design, ADRs (see
  [Architecture decision records](#architecture-decision-records)) and
  evidence; `website/` is presentation and publication built from
  repository-local inputs.
- Component `docs/` and `design/` directories stay inside their component.
  `website/components/content/` is generated from component documentation by
  `website/scripts/import-components.mjs`; never hand-edit it.
- The legacy .NET archive under `website/static/legacy/` and its redirects are
  preserved as-is. Do not rebuild or repoint them without the documented pinned
  source.
