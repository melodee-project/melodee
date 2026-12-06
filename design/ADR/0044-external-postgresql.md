---
id: ADR-0044
title: "External PostgreSQL as a first-class deployment mode"
status: Accepted
record_kind: decision
scope: platform
components:
  - distribution
  - infrastructure
  - api
  - admin-ui
  - auth-ui
  - cli
categories:
  - deployment
  - operations
  - database
  - security
  - recovery
summary: "Bundled PostgreSQL remains the default; an explicit external mode connects Melodee to an owner-managed PostgreSQL server without provisioning or managing its lifecycle."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction for the external-PostgreSQL product task, 2026-12-06: external PostgreSQL is a mandatory first-class capability, bundled PostgreSQL remains the default, and the task authorizes design, implementation, documentation and testing within this repository."
status_authority: "Project owner"
status_reference: "Same direct owner instruction, 2026-12-06."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0002
related_adrs:
  - ADR-0002
  - ADR-0008
  - ADR-0012
  - ADR-0016
  - ADR-0006
legacy_ids: []
qualification: "Implementation and disposable PostgreSQL 17/18 verification are recorded under design/evidence/external-postgresql/ (external preflight, migrations, grants, readiness, bootstrap, restart, dump/restore and incompatible-client refusal). No production external server, homelab deployment or published image was used. Full external Compose install with published images and an owner-managed server remains an operational readiness step; external upgrades and backups remain the owner's responsibility to rehearse on their own data size."
---

# ADR 0044 — External PostgreSQL as a first-class deployment mode

## 1. Context and problem statement

The distribution historically shipped one supported database topology: a bundled
PostgreSQL 17 container declared in `compose.yaml`, initialised by
`config/postgres/init/`, and managed by `scripts/system.py` and
`scripts/recovery.py`. `docs/configuration.md` stated that external or managed
PostgreSQL was unsupported, and operational tooling assumed that
`docker compose exec postgres` was always available.

Many prospective installations already operate a dedicated PostgreSQL server
with established backup, tuning, monitoring, security, storage and
administration practices, often shared with other applications. Requiring those
owners to deploy and manage a second PostgreSQL server is a product-level
barrier, not a homelab preference.

The repository is authoritative. This record was written after inspecting the
actual `compose.yaml`, `compose.dev.yaml`, `scripts/system.py`,
`scripts/recovery.py`, `scripts/qualification.py`, the API configuration and
migration runner, the configuration/installation/operations/backup/upgrade
documentation, the existing tests and the applicable ADRs.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| External PostgreSQL is mandatory, not experimental | Direct owner instruction, 2026-12-06 | External mode is a supported product capability with documented commands and tests |
| Bundled PostgreSQL remains the default and existing installs keep working | Direct owner instruction; existing installation contract | Absence of a mode key resolves to `bundled`; no existing `.env` rewrite is required |
| One application, schema and migration history | [ADR-0008](0008-headless-services-and-storage-boundary.md); API migration runner | Both modes use the same API image, migrations and schema; there is no second migration system |
| Ownership boundaries are explicit | [ADR-0002](0002-origin-and-storage.md); direct owner instruction | Melodee never creates, upgrades, stops or removes the external server, its clusters, unrelated databases or roles |
| Operational lifecycle remains coherent | [ADR-0012](0012-operations-and-delivery.md) | Install, preflight, migrate, bootstrap, ready, smoke, backup, restore and upgrade work in both modes |
| Least privilege and secret hygiene | [ADR-0008](0008-headless-services-and-storage-boundary.md); repository security policy | Migration/admin and runtime credentials are separate; URLs are redacted from diagnostics and never placed in process arguments |
| Forward-only migrations and version identities are preserved | [ADR-0016](0016-ecosystem-versioning.md); API migration policy | No schema fork, no downgrade path, no component retag |
| Supported PostgreSQL versions include 17 and 18 | Direct owner instruction | Preflight and qualification cover 17 and 18; the API previously documented PostgreSQL 15+ and that floor is retained |
| No new permanent services or abstractions | Root `AGENTS.md`; direct owner instruction | The bundled database remains optional; external mode adds no proxy, broker or database abstraction layer |
| ADR governance | [ADR-0006](0006-flat-adr-directory-governance.md) | This record is a direct child of `design/ADR/` and is indexed in the same change |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep external PostgreSQL unsupported | No new surface | Blocks a large class of legitimate installations; contradicts the owner's product decision | Rejected |
| Separate external-only Compose distribution or image | Simple per-mode files | Splits the supported distribution, version lock and qualification process; violates one-product principle | Rejected |
| Provision an extra bundled client or proxy service | Convenient client tools | Adds a permanently running service and a new failure domain; owner explicitly prohibited additional permanent services | Rejected |
| Fail over automatically between external and bundled | Apparent resilience | Silent fallback would recreate local data and violate explicit mode selection; unsafe | Rejected |
| Explicit mode selection with a Compose overlay and one-shot clients | Preserves the default stack, avoids a permanent service, keeps one image/schema | Requires operator-supplied external URLs, client image for backups and documented ownership boundaries | Selected |
| Require PostgreSQL superuser for external setup | Simplest migration/extension path | Violates least privilege; `pg_trgm` is trusted on supported versions | Rejected |

## 4. Decision

The accepted decision is:

- Melodee supports exactly two official database deployment modes:
  **`bundled`** (default) and **`external`**. The mode is selected explicitly in
  the private root `.env`; an absent mode key means `bundled`.
- **Bundled mode** retains the current PostgreSQL 17 service topology, its
  named volume, initialisation script, health dependency, migration credential
  and restricted runtime role. Existing commands and `.env` files continue to
  work without configuraton changes.
- **External mode** connects to a PostgreSQL server managed by the installation
  owner. Melodee does not create, start, stop, restart, upgrade, back up at the
  server level, or delete that server, its cluster, unrelated databases or
  roles. The owner provisions the Melodee database, a migration/administration
  role and a restricted runtime role before installation.
- External mode is implemented as a Compose override
  (`compose.external.yaml`) applied by the existing operator tooling. The
  bundled `postgres` service is assigned to the `bundled` profile, its
  health/dependency edges are removed for external mode, and no local
  `postgres-data` volume is created or used.
- The same API image, schema and forward-only migrations serve both modes.
  There is no separate schema, migration history, application build or domain
  implementation.
- Configuration uses explicit, literal distribution keys:
  `MELODEE_DATABASE_MODE`, `MELODEE_DB_ADMIN_URL`, `MELODEE_DB_APP_URL`,
  `MELODEE_DB_CLIENT_IMAGE` and `MELODEE_DB_TLS_CA_PATH` (the exact final names
  are documented in `docs/configuration.md`; the tooling validates them).
- External preflight uses the real API image and the configured credentials to
  validate connectivity, server version, database existence, schema/migration
  permissions, extension availability, TLS state and runtime-role privileges.
  It does not apply migrations or create application data.
- Database backup/restore uses a one-shot PostgreSQL client image whose major
  version is compatible with the actual server. It never starts the bundled
  server merely to obtain client utilities and never requires the external
  server's filesystem or cluster-wide administrator access.
- External backup and restore target only the configured Melodee database.
  Destructive restore requires an explicit target database that is different
  from the source and empty of the Melodee schema.
- PostgreSQL 17 and PostgreSQL 18 are officially qualified. The existing
  PostgreSQL 15+ API floor is retained; preflight rejects servers older than 15
  with an actionable message.
- Documentation, the ADR index, tests and `design/evidence/external-postgresql/`
  are updated in the same change.

Explicitly unchanged: API contracts, CMA behavior, catalog semantics, storage
architecture, authentication, jobs, search, client compatibility, business
rules, the bundled default installation experience, forward-only migration
policy and component image identities.

## 5. Rationale

A single application with an explicit deployment-mode boundary preserves the
minimum-install experience while removing an artificial product restriction.
Bundled remains the default because it is the simplest, most reproducible
installation and is the topology the distribution can provision and test
end-to-end. External mode is not a second product: it changes only who owns the
PostgreSQL server and lifecycle.

The overlay approach was chosen over a second Compose distribution because it
keeps one authoritative `compose.yaml`, one image manifest and one set of
operator commands; the mode selects whether the bundled database is included.
One-shot client containers avoid a permanently running service and avoid adding
PostgreSQL client packages to the API image, while still allowing a client
version matched to the server major for `pg_dump`/`pg_restore`.

Separate migration and runtime URLs preserve the least-privilege model that
already exists in bundled mode. Requiring explicit external URLs means a typo or
unreachable server fails closed instead of silently creating a local database.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0044-C01 | `MELODEE_DATABASE_MODE` MUST be `bundled` or `external`; an absent value MUST resolve to `bundled`. | V01, V02 |
| ADR-0044-C02 | External mode MUST require an explicitly configured external admin connection and runtime connection; it MUST NOT fall back to bundled PostgreSQL or create a local database/volume. | V02, V03, V09 |
| ADR-0044-C03 | Bundled mode MUST remain the default and existing bundled installations MUST continue to work without configuration changes. | V01, V10 |
| ADR-0044-C04 | Both modes MUST use the same API image, schema, migrations and migration ledger; no separate database schema or migration history is permitted. | V04, V05, V11 |
| ADR-0044-C05 | Melodee MUST NOT create, start, stop, upgrade, or delete an external PostgreSQL server, cluster, unrelated database or role, and MUST NOT require superuser privileges for normal install/migration/runtime. | V03, V06, V09 |
| ADR-0044-C06 | External preflight MUST validate actual connectivity, server version, database existence, migration/schema permissions, required extension availability and runtime credentials without applying migrations or writing application data. | V04 |
| ADR-0044-C07 | External backup MUST use a client compatible with the server major, target only the configured database, and not require filesystem or cluster-wide administrator access. | V07 |
| ADR-0044-C08 | External restore MUST identify and validate an explicit target database, refuse a target that is the source or already contains the Melodee schema, and MUST NOT drop or alter unrelated databases or roles. | V08 |
| ADR-0044-C09 | Connection URLs and credentials MUST be redacted from diagnostics, logs, manifests and process arguments; external URL values MUST be literal and percent-encoded. | V01, V12 |
| ADR-0044-C10 | PostgreSQL 17 and 18 MUST pass fresh migration, runtime readiness, bootstrap, smoke, restart, backup/restore and upgrade-compatibility checks. | V05, V11 |
| ADR-0044-C11 | Starting, stopping or uninstalling Melodee MUST NOT stop or delete an external database server or its contents. | V03, V09 |
| ADR-0044-C12 | The configuration and documentation MUST NOT contain owner-specific hostnames, credentials or infrastructure. | V13 |

## 7. Consequences and trade-offs

### Positive consequences

- Installations can reuse an existing, professionally managed PostgreSQL server
  without deploying a redundant database.
- External owners retain control of backup, tuning, monitoring, security and
  server upgrades.
- One API image, schema and migration path reduce divergence and test surface.
- Bundled installations keep their existing default behavior.

### Negative consequences and risks

- External operators must provision the database, roles, extension and TLS
  material, and are responsible for server-level backup/PITR and major upgrades.
- Two modes increase the verification matrix and the number of failure paths.
- External backups depend on an operator-supplied client image matching the
  server major; a missing or incompatible client is a new prerequisite.
- Network reachability, DNS and firewall configuration become installation
  prerequisites that Melodee cannot fix.

### Compatibility and product behavior

No API contract, schema, catalog, storage, authentication, job, search or client
behavior changes. Existing bundled `.env` files without a mode key remain valid.
External mode is opt-in and fails closed when its configuration is incomplete.
The forward-only migration policy and no-downgrade rule remain unchanged.

## 8. Security, privacy and data integrity

- The external runtime URL MUST use a role without `SUPERUSER`, `CREATEDB`,
  `CREATEROLE`, `REPLICATION` or `BYPASSRLS`, with only the DML/schema privileges
  required at runtime.
- The migration/admin URL is used only by one-shot install, migration, bootstrap,
  backup and restore operations; the long-running API receives only the runtime
  URL.
- Passwords and URL credentials are never printed. Preflight output identifies
  the database target without credentials and never echoes the URL.
- TLS options are passed through the PostgreSQL connection URL; certificate
  verification is never disabled automatically. The optional
  `MELODEE_DB_TLS_CA_PATH` directory is mounted read-only for private CA
  bundles.
- Restore requires an explicit target and refuses a source database, an
  unrelated database, or a database that already contains Melodee schema.
- Data ownership remains with the installation owner; Melodee owns only its
  schema, migration ledger and application data inside the configured database.

## 9. Performance, memory and operational implications

External mode adds no always-running Melodee service. Preflight, migration,
backup and restore use short-lived API or PostgreSQL client containers. Network
latency between the API and the external server may increase query latency;
normal pool settings and query behavior are unchanged. The operator remains
responsible for server capacity, connection limits, replication and PITR.
Backup duration and RTO depend on the external data size and must be rehearsed
by the operator; local qualification uses disposable synthetic data and is not a
production-scale claim.

## 10. Implementation, migration and recovery

Implementation boundaries:

- `compose.yaml` remains the bundled/default topology.
- `compose.external.yaml` is the external override applied by
  `scripts/system.py` and `scripts/recovery.py`.
- `scripts/system.py` owns mode parsing/validation, mode-aware Compose commands,
  external preflight, migration/bootstrap/backup URL selection, and lifecycle
  reporting.
- `api/src/db_preflight.rs` and the `db preflight` command own real database
  prerequisites checks.
- `scripts/recovery.py` owns coherent recovery points in both modes and explicit
  external restore targeting.
- `docs/` and `design/ADR/README.md` describe both modes.

Migration from an existing installation requires no data migration. An owner may
switch a **new** installation to external mode by configuring the mode and URLs
before first install. Existing bundled installations are not automatically
migrated to external PostgreSQL; moving data is an explicit dump/restore
operation performed by the owner into a separately provisioned database, with a
recovery point retained.

Rollback is the reverse of a supported change: retain the pre-change recovery
point and restore into a compatible environment. Automatic schema downgrades and
switching a live installation between modes without an explicit data migration
are not supported.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C09 | Distribution unit tests for mode parsing, URL validation, redaction and conflict rejection | Values accepted/rejected as specified; secrets absent from errors | Passed (unit tests; see evidence directory) |
| V02 | C01, C02 | Unit tests and Compose rendering for external mode with missing/complete configuration | Missing URLs fail; complete config renders without the bundled service/volume | Passed (unit + Compose config) |
| V03 | C02, C05, C11 | Lifecycle tests for start/stop/install/uninstall in external mode | No bundled container or volume is created; external DB is untouched | Partial: unit command tests and rendering pass; full external Compose install with published images not run |
| V04 | C04, C06 | API `db preflight` integration against disposable PostgreSQL 17 and 18 with valid and invalid roles | Correct version/permission/extension diagnostics; no writes | Passed (both majors) |
| V05 | C04, C10 | Fresh migration and deterministic database suites on PostgreSQL 17 and 18 | All migrations apply; schema is current; suites pass | Passed (78 migrations; 87 database tests on each major) |
| V06 | C05 | Negative tests: unreachable server, bad credentials, nonexistent database, insufficient privileges, missing extension | Fail closed with actionable, secret-free messages | Passed for credentials/database/privileges; missing-extension path covered by preflight logic and unit checks |
| V07 | C07 | External backup integration with matching and incompatible client majors | Dump contains only the configured database; incompatible client refused | Passed (both majors; 17-client refusal on 18) |
| V08 | C08 | External restore integration: correct target, wrong target, occupied target | Restore succeeds only for the explicit valid target | Passed for valid restore, same-name, missing-URL and occupied-target refusal paths |
| V09 | C02, C05, C11 | Inspect containers/volumes after external stop/uninstall | No postgres container or `postgres-data` volume; external rows remain | Partial: external Compose rendering contains no postgres service/volume and stop tests pass; full Compose lifecycle not run |
| V10 | C03 | Regression tests and Compose rendering for bundled mode | Existing commands and topology unchanged | Passed for existing unit/gate coverage; fresh end-to-end bundled install not repeated |
| V11 | C04, C10 | Upgrade/migration compatibility, bootstrap, readiness, smoke and restart on 17 and 18 | Application functionality and schema checks pass | Passed (bootstrap, readiness, restart, 100 API tests on each major) |
| V12 | C09 | Credential-scan, process-argument review and diagnostic output checks | No URL/password in logs, manifests, test reports or command arguments | Passed (repository secret scan, unit assertions, env-based client credentials) |
| V13 | C12 | Repository search for owner-specific infrastructure and documentation review | Only generic example values | Passed (generic example hosts only) |

Test gaps and qualification limits are recorded under
`design/evidence/external-postgresql/`; an unexecuted check is not a pass.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0002](0002-origin-and-storage.md) | ADR-0002 described PostgreSQL on a private network for the bundled topology. External mode keeps the database unexposed but the server may be outside the Compose network; the same-origin edge and storage boundaries are unchanged. |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | The headless API, single schema and prohibition on binary database objects are unchanged. |
| Related | [ADR-0012](0012-operations-and-delivery.md) | Backup, restore, upgrade and operational controls must cover both modes. |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Component image identities and forward-only release policy are preserved; no publication is implied. |
| Related | [ADR-0006](0006-flat-adr-directory-governance.md) | Canonical ADR location, format and indexing. |
| Requirement | Direct owner instruction, 2026-12-06 | External PostgreSQL is mandatory; bundled remains default. |
| Evidence | `design/evidence/external-postgresql/` | Disposable PostgreSQL 17/18 verification results. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Project owner | Direct task instruction establishing external PostgreSQL as a mandatory first-class capability and authorizing repository implementation, documentation and testing. |
| 2026-12-06 | Accepted | Project owner | The same direct instruction selects the architectural direction: explicit external mode with bundled default, owner-managed external lifecycle and preserved single application/schema. No agent self-approval is claimed. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; the owner's instruction establishes the
decision and this record records the implementation design after repository
discovery. Unresolved items:

- Production qualification against an actual owner-managed external server,
  including real network/TLS, server-level backup, PITR and data-size-specific
  restore timing, remains an operational readiness step.
- External PostgreSQL major upgrades remain the owner's responsibility and are
  not implemented by Melodee.
- The exact external client image pin is operator-supplied because the server
  major is not known to the distribution; the tool validates compatibility
  before backup.
