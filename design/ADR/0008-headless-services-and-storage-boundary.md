---
id: ADR-0008
title: "Headless applications and the database boundary"
status: Accepted
record_kind: decision
scope: platform
components:
  - api
  - admin-ui
  - auth-ui
  - cli
categories:
  - architecture
  - database
  - storage
  - boundaries
summary: "Headless API and separately built UIs with normalized metadata and an unconditional prohibition on binary objects in every Melodee database."
date_recorded: "2026-11-28"
date_proposed: null
date_accepted: "2026-11-28"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0007
  - ADR-0009
legacy_ids:
  - "api/0002"
  - "design/adr/api/0002-headless-services-and-storage-boundary.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0008. Historical status is preserved; the record is not reapproved or automatically demoted."
---

# ADR 0008 — Headless applications and the database boundary

## 1. Context and problem statement

Coupling the API and the administrative UI made the previous rewrite harder to
work with. The admin UI did not consistently serve editing and platform
operations, and the reported database footprint raised concerns about schema
efficiency. The user explicitly rejects storing binary objects in a database.

Three problems therefore had to be settled together. Application boundaries: an
API embedded in its own administrative UI cannot be reused by other clients and
pulls presentation concerns into the service. Data shape: a database carrying
files, blobs or encoded payloads becomes a second storage engine with its own
backup, migration and recovery behavior. Access boundaries: independent clients
need contracts that can be versioned instead of sharing an internal API.

This record is the baseline 0.1.0 direction (decision register D10–D15 and D30)
dated 2026-11-28. It is a legacy record migrated to the flat ADR repository; its
original approval authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The API must be headless and reusable by other clients | Recorded context and decision in this ADR | `melodee-api` is a Rust/PostgreSQL modular service with no embedded UI |
| Admin UI must consistently serve editing and platform operations | Recorded context in this ADR | Administrative capability moves into a separately built UI over the API |
| An explicit user rejection of binary objects in a database | Recorded context in this ADR; reaffirmed in [AGENTS.md](../../AGENTS.md) | Unconditional prohibition, with no exception mechanism |
| Normalized structured Catalog metadata and justified indexes | Recorded decision in this ADR | Derived projections and indexes require measured access patterns |
| Independent application releases | Recorded consequences in this ADR; [ADR-0016](0016-ecosystem-versioning.md) | Requires versioned contracts rather than shared internals |
| Reusable code shared across binaries | Recorded decision in this ADR | Crates depend on narrow domain interfaces, never on the application executable |
| Existing native clients must not be discarded | Recorded decision in this ADR | Android and MeloAmp are retained or refactored; a general-use CLI is added over the API |
| Auth persistence must honour the same storage boundary | Recorded consequences in this ADR; [ADR-0010](0010-native-authentication.md) | Protected credential objects live outside the database |

## 3. Alternatives considered

The original record states the decision and its consequences directly; it does
not tabulate options. The alternatives below are the ones its recorded context
and decision text exclude. Dispositions are attributed to the recorded decision.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the API coupled to its administrative UI | One deployable, shared code | Made the previous rewrite harder; UI did not consistently serve editing and platform operations; blocks other clients | Rejected by the recorded decision |
| Store binary objects in the database (audio, artwork, thumbnails, protected objects or encoded payloads) | Transactional publication with the metadata row; one backup source | User explicitly rejects it; database footprint and schema efficiency concerns; backup and migration bloat | Rejected unconditionally, with no exceptions |
| Split every internal domain into its own microservice | Strong isolation per domain | Operational surface and distributed failure modes multiply; separation does not require it | Rejected as unnecessary |
| Headless modular service plus separately built admin and auth UIs and a CLI, with managed filesystem objects | Independent clients, versioned contracts, one storage boundary | Requires explicit file/database consistency and recovery contracts | Selected |

## 4. Decision

The recorded decision is:

1. Build `melodee-api` as a headless Rust/PostgreSQL modular service.
2. Build the admin UI and the auth UI separately.
3. Use the selected React/Vite/Mantine/React Router v7 admin stack.
4. Retain and refactor Android and MeloAmp, and expose a general-use CLI over the
   API.
5. Reusable crates depend on narrow domain interfaces rather than on the
   application executable.
6. Normalize structured Catalog metadata and justify derived
   projections/indexes by measured access patterns.
7. **Never store binary objects in any Melodee database. No exceptions.** This
   covers audio, artwork, thumbnails, uploads, protected credential objects,
   opaque binary evidence, compressed payloads, and binary objects encoded in
   text or JSON. Use managed filesystem objects and database
   metadata/references instead.

What remains unchanged: separation does not require each internal domain to
become a microservice, and the decision does not itself authorize a particular
runtime topology. It selects one API, separately built browser applications and a
CLI over the same contract.

## 5. Rationale

Recorded rationale, taken from the context and decision text: coupling the API to
the administrative UI made the previous rewrite harder to work with, and the admin
UI did not consistently serve editing and platform operations. The reported
database footprint raised concerns about schema efficiency. The user explicitly
rejects storing binary objects in a database.

Inferred from the recorded decision text: a headless API with a published
contract lets browser applications, the CLI and retained native clients evolve
independently while one server owns state; narrow domain interfaces let shared
crates be tested and reused without depending on the executable; and
distinguishing managed filesystem objects from database metadata is what keeps
the reported footprint proportional to structured data rather than payloads.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0008-C01 | `melodee-api` MUST be a headless modular Rust/PostgreSQL service; it MUST NOT embed or serve an administrative UI as part of its application logic. | V01 |
| ADR-0008-C02 | The Admin UI and the Auth UI MUST be built and released separately from the API and must consume the API contract. | V01 |
| ADR-0008-C03 | No Melodee database MUST store binary objects of any kind: audio, artwork, thumbnails, uploads, protected credential objects, opaque binary evidence, compressed payloads, or binary objects encoded in text or JSON. There are no exceptions. | V02 |
| ADR-0008-C04 | Binary objects MUST be held as managed filesystem objects with database metadata and references. | V02 |
| ADR-0008-C05 | Structured Catalog metadata MUST be normalized; a derived projection or index MUST be justified by measured access patterns. | V03 |
| ADR-0008-C06 | Reusable crates MUST depend on narrow domain interfaces, never on the application executable. | V04 |
| ADR-0008-C07 | Independent application releases MUST rely on a versioned contract rather than shared internal APIs or vendored internal types. | V04 |
| ADR-0008-C08 | The separation MUST NOT be taken as a mandate to split each internal domain into a microservice. | V05 |
| ADR-0008-C09 | Migration and schema checks MUST detect binary column types and disguised payloads, including encoded content in text or JSON. | V02 |

## 7. Consequences and trade-offs

### Positive consequences

- One authoritative server owns catalog, storage, authentication, sessions and
  contracts; every client consumes the same contract.
- Administrative and sign-in experiences can be released independently of the
  API and of each other.
- Database size and migrations stay proportional to structured metadata rather
  than to media or credential payloads.
- Narrow crate interfaces make shared domain code testable without the
  application executable.
- Existing Android and MeloAmp investment is preserved rather than rewritten.

### Negative consequences and risks

- File/database publication and backup need explicit consistency and recovery
  contracts, because atomicity across the filesystem and PostgreSQL is not
  assumed.
- Auth library persistence must fit the same boundary, which constrains library
  selection.
- Migration checks must catch disguised payloads as well as binary column
  types, or the prohibition will be bypassed accidentally.
- Independent application releases require versioned contracts and coordinated
  consumer updates.
- The unconditional boundary can require redesign when a third-party component
  assumes database blob storage.

### Compatibility and product behavior

This is an architectural boundary decision. It does not change the wire contract
by itself, but it determines what every application may assume: the API is
authoritative and browser applications and the CLI never touch PostgreSQL or
media storage directly. Clients retain their identities and upgrade paths; the
change is in how they integrate, not in what the product offers. No existing
capability is removed by the boundary.

## 8. Security, privacy and data integrity

The prohibition is a security and integrity control as well as a storage
decision. Media, artwork and protected credential objects on the filesystem stay
behind the storage boundary and are served through the API; no browser
application or CLI receives filesystem access. Protected credential objects MUST
NOT be persisted in the database, including when encoded as text or JSON, so that
database backups do not become credential backups. Authentication and session
semantics remain owned by the API under [ADR-0010](0010-native-authentication.md)
and [ADR-0015](0015-browser-session-boundary.md). The record introduces no new
trust boundary and grants no client privilege.

## 9. Performance, memory and operational implications

No benchmark is recorded in the original record. The decision has explicit
operational implications: the database stays compact, backup and restore cover
two stores with an explicit consistency contract, and derived projections or
indexes must be justified by measured access patterns rather than added
speculatively. The validation register tracks the database-footprint and
representative-lookup work (V05) as open; this record does not assert a measured
result. Media throughput, streaming and storage-volume performance are governed
by [ADR-0009](0009-storage-and-ingestion.md).

## 10. Implementation, migration and recovery

Detailed contracts are
[api/design/SPEC.md](../../api/design/SPEC.md),
[api/design/architecture/03-storage-and-media.md](../../api/design/architecture/03-storage-and-media.md),
[api/design/architecture/06-auth-and-security.md](../../api/design/architecture/06-auth-and-security.md)
and
[api/design/architecture/07-api-and-clients.md](../../api/design/architecture/07-api-and-clients.md).
Implementation must provide the modular headless service, separately built UIs
and CLI, narrow crate interfaces, normalized metadata with justified projections,
and managed filesystem publication with metadata references.

Migration must prove the absence of stored payloads: checks cover binary column
types and encoded content in text or JSON, and cover auth library persistence as
well as catalog tables. Recovery is the file/database consistency contract:
publication and backup must define how an interrupted write is detected and
repaired rather than assumed atomic. This record was migrated on 2026-12-05 with
its substance unchanged; recovery of the pre-migration document is a Git
operation on the migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0008-C01, C02 | Runtime and build review: separate build targets and deployables for API, Admin UI and Auth UI | No administrative UI is embedded in the API; each application builds independently | Planned |
| V02 | ADR-0008-C03, C04, C09 | Schema inspection plus migration and payload checks, including encoded text/JSON cases | No binary column or disguised payload exists; media and protected objects are filesystem objects with metadata references | Planned; validation V04 and acceptance A30, A35–A40 |
| V03 | ADR-0008-C05 | Schema review and representative lookup measurement on a synthetic fixture | Projections and indexes are justified by measured access patterns | Planned; validation V05 |
| V04 | ADR-0008-C06, C07 | Crate dependency review and contract-consumer checks | Reusable crates depend on domain interfaces; consumers pin a versioned contract | Planned; validation V20 |
| V05 | ADR-0008-C08 | Runtime topology review | No internal domain is forced into its own microservice | Planned; validation V11 |

The original record cites validation V04–V07, V11 and V20 and acceptance A30 and
A35–A40. The validation register reports those items open or partial at the
migrated baseline, so no check is claimed as passed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0007](0007-canonical-catalog.md) | Defines the canonical identities and normalized catalog metadata this boundary stores |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Owns physical Storage Volumes, filesystem publication and recovery |
| Related | [ADR-0010](0010-native-authentication.md) | Authentication lives in the API, with protected credential objects outside the database |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Browser and native session shapes served by the headless API |
| Requirement | [api/design/SPEC.md](../../api/design/SPEC.md) | Service contract referenced by the original record |
| Requirement | [api/design/architecture/03-storage-and-media.md](../../api/design/architecture/03-storage-and-media.md) | Storage and media contract |
| Requirement | [api/design/architecture/06-auth-and-security.md](../../api/design/architecture/06-auth-and-security.md) | Authentication and security contract |
| Requirement | [api/design/architecture/07-api-and-clients.md](../../api/design/architecture/07-api-and-clients.md) | API and client integration contract |
| Evidence | [api/design/VALIDATION.md](../../api/design/VALIDATION.md) | Validation items V04–V07, V11 and V20 cited by the original record |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A30 and A35–A40 cited by the original record |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Baseline 0.1.0 direction, decision register D10–D15 and D30 |
| 2026-11-28 | Accepted | Not preserved | Accepted with an unconditional binary-data prohibition; the original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0008 |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. The missing original approval provenance requires a separate owner
confirmation or durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the recorded architectural
boundary, not behavior inferred from code. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0008).
- File/database consistency and recovery contracts are required by this record
  but are not defined here; [ADR-0009](0009-storage-and-ingestion.md) owns the
  storage side.
- Validation V04–V07, V11 and V20 and acceptance A30 and A35–A40 have no
  recorded execution evidence in this record.
- The boundary's effect on third-party components that assume database blobs is
  unresolved and must be reported rather than silently exempted.
