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

## Versions and tags

The root `VERSION` is the product SemVer version; `versions.lock.json` records the
distribution status and each component's source version. Root release tags are
`v<SemVer>`; component tags use `<component>-v<version>`. A root tag is a source
baseline, not a publication or a production qualification: it must not publish
component images or create an application release.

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
- Before implementing any change, read the architecture decision records that
  govern it: the root `design/adr/` index (including the
  `design/adr/<component>/` sub-index of the affected component) and
  `api/design/DECISIONS.md`. Never implement against a decision an existing
  record supersedes or amends, and name the governing records in the work
  report.
- Preserve working functionality. Report completed scope, changed files,
  commands, literal results, remaining defects and next steps. Do not claim a
  test passed if it did not run.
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

ADRs are mandatory, not optional documentation. The root `design/adr/`
directory is the single home for **all** ADRs in this repository: distribution
records live at its top level and component records under
`design/adr/<component>/` (`api/`, `cli/`, `auth-ui/`). Every level maintains a
`README.md` index (`design/adr/README.md`, `design/adr/api/README.md`,
`design/adr/cli/README.md`, `design/adr/auth-ui/README.md`) that must be updated
in the same change that adds or retires a record. Component `design/` trees
never hold ADRs.

**Read before developing.** Before starting any implementation, read the
applicable ADR indices and records plus `api/design/DECISIONS.md`. If a change
touches a governed area (catalog identity, storage, auth, sessions, contracts,
versioning, ingestion, reporting), the governing records are part of the design
input, and the work report must reference them.

**Create an ADR when** the work:

- establishes or alters an architectural boundary, a contract-affecting or
  versioning choice, or a storage, security or operations posture with lasting
  consequences;
- supersedes, amends or refines an existing record;
- changes direction on an accepted decision, including an owner-directed
  change.

Routine technical choices inside an accepted design (naming, refactors,
library-internal mechanics) do not require an ADR; they belong in code and the
component changelog.

**Routing.** Distribution-level decisions are recorded at the top level of
`design/adr/`. A component's internal decisions are recorded under
`design/adr/<component>/`. Child records refine upstream records and never
supersede them; supersession happens where the upstream record lives, with an
explicit link. `admin-ui/` has no subdirectory of its own; its decisions are
recorded at the top level as distribution-level records until a first
component-specific record justifies creating `design/adr/admin-ui/`.

**Numbering and shape.** Use the next free number in the directory; never
duplicate or silently renumber a record. Every record opens with
`# ADR NNNN — Title` and a `Status:` line whose leading state is exactly one
of `Proposed`, `Accepted` or `Superseded` (with date, and
`Supersedes:`/`Amends:`/`Refines:` links when applicable), followed by
`Context` and `Decision` sections. Only the owner accepts a decision; an agent
may file a record as `Proposed` and must not mark one `Accepted` on the owner's
behalf.

**As-built and reconstructed records.** When the original rationale for an
established decision is not on record, do not invent it. Document the current
implementation instead, labeled `As-built (reconstructed)`: cite the evidence
relied on (source paths, tests, commits, changelog and design documents), mark
any inferred rationale explicitly as inference, and never present inference as
owner intent. Such records stay `Proposed` until the owner confirms the
description is accurate.

**Amend-on-contact.** Work that touches a load-bearing area with no governing
record must record what its investigation established, in the same change: an
as-built record when the original decision rationale is not on record, or a
`design/DECISIONS.md` entry for API decisions when the choice itself is still
open. Do not silently rely on, or silently change, undocumented behaviour.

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
