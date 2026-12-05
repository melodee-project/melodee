# Dynamic Playlist implementation plan

## Phase map and current status

| Phase | Status as of 2026-12-05 | Depends on | Required result |
|---|---|---|---|
| DP-00 — Design and execution baseline | DOCUMENTED; proposed ADR acceptance pending | Owner review of the five linked proposals | Fixed decisions, source baseline, fixtures, acceptance inventory |
| DP-01 — Definition model, lifecycle and authority | NOT STARTED | DP-00 decisions accepted | Additive storage, personal/catalog boundary, activation and revision rules |
| DP-02 — MQL field and community privacy | NOT STARTED | DP-01 | Consent-based community membership, typed registry, qualified-play ordering inputs |
| DP-03 — Shared evaluation sessions | NOT STARTED | DP-01, DP-02 | Stable bounded shuffle, paging, exclusions, cancellation and cleanup |
| DP-04 — Native/admin HTTP contracts | NOT STARTED | DP-01–03 | Real lifecycle/preview/evaluation APIs, scopes, generated consumers |
| DP-05 — Definition and snapshot interchange | NOT STARTED | DP-03, DP-04 | Preview/apply import, repeatability, lossless definition export, actual snapshots |
| DP-06 — Admin UI discovery, list and detail | NOT STARTED | DP-04 | Authorized navigation, searchable lists, definition detail and evaluated preview |
| DP-07 — Complete Admin UI management | NOT STARTED | DP-05, DP-06 | Create/edit/copy/delete/activate/deactivate/import/export/artwork and failure UX |
| DP-08 — CLI and protocol parity | NOT STARTED | DP-04, DP-05 | Matching CLI workflows and populated OpenSubsonic/Jellyfin dynamic playlists |
| DP-09 — Integrated verification and handoff | NOT STARTED | DP-01–08 | Exact fixture results, browser/security/scale evidence, truthful completion ledger |

**Overall feature status: implementation incomplete.** The existing backend
slice is not full C# parity. This change creates a plan and proposed decisions;
it does not implement the feature, accept the ADRs, migrate private data,
publish a release or qualify production.

Status vocabulary for this table: NOT STARTED, IN PROGRESS, IMPLEMENTED,
VERIFIED, or BLOCKED with a precise dependency. DP-00's DOCUMENTED status refers
only to this planning deliverable. For every phase also record implementation,
automated verification and real-world qualification separately in section 15.
Never change a phase to VERIFIED from a code inspection, mock-only screenshot
or an earlier phase's passing gate.

## Coding agent start prompt

Copy the following block into the coding agent's implementation assignment.
Adding this prompt to the document does not start implementation or accept
Proposed ADRs. The executing agent must use the owner's actual acceptance
record and existing authorization; it must not invent either.

~~~text
Implement the complete Dynamic Playlist feature in:

  /home/steven/src/melodee-project/melodee

Use this document as the implementation specification and progress ledger:

  design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md

Your assignment covers ALL phases DP-00 through DP-09, including the API,
Admin UI, CLI, OpenSubsonic/Jellyfin adapters, contract generation, migrations,
tests, documentation, operational bounds and integrated acceptance. Execute
the documented design. Do not substitute another planning exercise, stop
after the backend/editor, or leave later phases as an unspecified follow-up.

START AND RESUME

1. Read the entire implementation plan before editing. Read root/component
   AGENTS.md instructions, applicable design/adr indices and governing ADRs,
   api/design/DECISIONS.md, acceptance criteria and current implementation
   status. Inspect Git status, actual source/tests/contracts and existing
   evidence. Preserve unrelated edits; never reset the working tree.
2. Resolve DP-00 from the owner's actual instructions. If the owner already
   accepted the exact proposed decisions, use that authorization and record
   its provenance without requesting it again. Do not accept Proposed ADRs
   on the owner's behalf or infer acceptance from this generated prompt.
   If acceptance is genuinely missing, identify the specific dependency and
   continue independently authorized preparation where possible.
3. Reconcile the top phase map and section 15 ledger against implementation
   and evidence. Resume the first eligible unverified phase. Do not reset
   completed work or trust a VERIFIED label whose required evidence is
   absent, stale or contradicted by source.
4. Reproduce the baseline blockers in section 14.1 rather than assuming they
   remain. This implementation assignment includes the minimal, separately
   documented baseline repairs necessary to pass its required gates,
   including those listed Auth UI/CLI inconsistencies if still present.
   Preserve contract authority, security policy and meaningful assertions;
   never change generated bindings or weaken checks merely to obtain green.

EXECUTION LOOP — REPEAT UNTIL ALL REQUIRED PHASES ARE VERIFIED

5. Select the next phase by its declared dependencies. Mark it IN PROGRESS
   in both the top phase map and section 15. State the scope briefly, then
   implement its complete packet using the fixed decisions, file ownership,
   request shapes, defaults, algorithms and privacy/authorization rules.
6. Implement and run the phase's mandatory section 12 tests, including unit,
   transaction/concurrency, contract, security, browser, protocol and CLI
   coverage as applicable. Use the exact synthetic memberships/conversions
   in sections 2, 7 and 10. Register new required suites in the real gate.
   Do not substitute mocks for required API-backed browser/protocol evidence.
7. Inspect and exercise the result, resolve defects and obtain any review
   required by the governing specification. Complete negative/error/retry/
   rollback/revocation paths, not only the successful demonstration.
8. Update affected contracts and regenerate all consumers together through
   the authoritative workflow. Prove repeated generation is deterministic.
   Update documentation, changelogs, maintained manifests, acceptance
   mapping, phase evidence and product/component status in the same packet.
9. Run the complete applicable component/root gates and all packet-specific
   acceptance checks against the final candidate. The root Admin UI
   --skip-e2e result is not complete browser evidence: run the full required
   Admin UI gate and real disposable browser/HTTPS scenarios explicitly.
   Run DP-09 performance, resource and contention checks as specified.
10. Only mark a phase VERIFIED when its whole scope exists, its mandatory
    tests and exit criteria pass, and the required full gates pass. Record
    implementation, automated verification and qualification separately.
    Code present but checks pending is IMPLEMENTED, not phase completion.
    A failed/omitted/ignored mandatory check is not a pass.
11. Keep both status tables synchronized. For every completed phase record
    the actual scope, governing ADRs, changed files, covered test IDs,
    evidence locations, commands, exit codes, literal verdicts, counts,
    warnings/gaps and next phase. A status/evidence edit after a gate
    invalidates that candidate's verdict; rerun the affected full gate
    before claiming completion. Keep final raw verdicts outside tracked
    files to avoid a repeated evidence-edit cycle.
12. Continue directly into the next eligible phase. Do not stop to ask for
    routine permission already granted by this assignment, save work for an
    optional later pass, or request approval after each normal phase.

NON-NEGOTIABLE COMPLETENESS AND BOUNDARIES

- Deliver all documented Admin UI actions through real navigation: create,
  edit, validate/preview, duplicate, delete/retire, activate/deactivate,
  import with review/apply, definition export, full evaluated snapshot
  export, artwork management and current-account rating-sharing controls.
- Preserve canonical Track identity, requesting-listener scope, personal/
  catalog authority, consent withdrawal, stable shuffle/pagination, total
  result caps, import idempotency and separate definition/snapshot meaning.
  No placeholders, disabled unfinished actions, empty protocol substitutes,
  first-page-only exports or undocumented semantic shortcuts.
- Preserve existing working behavior and the documented compatibility path.
  Do not redesign accepted choices, silently amend ADRs or reduce acceptance
  scope. A genuine design contradiction needs a precise recorded amendment
  or dependency; continue unaffected eligible work without bypassing it.
- Use unique disposable databases, storage, project names, ports and
  synthetic media. Do not touch the owner's NAS/library, production system,
  existing development volumes or private exports. Never store binary
  objects in PostgreSQL or put credentials/private payloads in artifacts.
- Keep AuthBoundary, HTTPS, origin/CSRF enforcement and server authorization.
  Use the API-owned MQL evaluator and authoritative OpenAPI artifact; never
  hand-edit vendored/generated bindings or add direct client database/media
  access. Do not modify the independent C#, Android or MeloAmp repositories.
- Missing real devices/corpus/provider access blocks that qualification,
  not synthetic implementation or automated verification. Complete every
  independently verifiable requirement and state external limits precisely.
- Do not suppress failures, vulnerabilities, warnings or skipped checks.
  No commit, push, release/tag, package/image publication, deployment,
  GitHub setting change or real-data import is authorized by this prompt.

BLOCKERS, CONTINUITY AND FINAL HANDOFF

If a hard dependency prevents progress, record its exact failing command or
missing owner decision, affected phases/tests, evidence, owning repair and
resume action. Mark only affected work BLOCKED. Do not treat difficulty,
an inconvenient test or missing production qualification as a reason to
abandon eligible implementation. Ask only for genuinely missing authority or
information, naming the instruction that requires it.

If the session must end before completion, leave a truthful checkpoint in
the plan: last verified phase, current files/work, tests run and remaining,
unresolved defects, exact next command/action and qualification limits.
Resume from that checkpoint in later turns; do not claim all work is done.

Your final completion report must account for every phase DP-00–DP-09 and
every applicable exit criterion/test ID. Summarize delivered API/UI/CLI/
protocol behavior, actual verification/gate results, warnings and remaining
external qualification. Call implementation complete only after all required
functionality and DP-09 acceptance are proven. Otherwise state the precise
unfinished scope and blocker. Do not end with an offer to implement the
remaining requested phases: continue doing the authorized work.

Begin by reading the plan and current repository, reconciling DP-00 and
baseline gates, then execute the first eligible implementation phase.
~~~

## 1. Purpose and agent execution contract

Implement MQL-backed Dynamic Playlists with complete browser management and
permanent API/CLI interchange, preserving the useful intent of the supplied
C# definitions. An implementation agent executes the choices below. It must
not choose a different grammar, privacy population, owner model, shuffle
algorithm, schema, route family or import conflict policy during coding.

Read the root and affected component AGENTS.md files, ADR indices,
[API decision register](../../api/design/DECISIONS.md),
[query architecture](../../api/design/architecture/02-query-and-playlists.md),
[execution guide](../../api/design/EXECUTION-GUIDE.md) and
[implementation status](../../api/design/IMPLEMENTATION-STATUS.md) first.
Inspect the live source and Git status at each phase; preserve unrelated owner
edits. Source paths described as new files below are implementation targets,
not a claim that those files exist.

The new ADRs are deliberately Proposed because only the owner may accept
architectural decisions. Their acceptance is the design entry condition for
the affected implementation; this planning request does not itself accept
these newly written choices. Once accepted, routine coding inside the fixed
choices needs no repeated design approval. A genuine contradiction requires a
specific proposed amendment and a recorded blocked dependency, not an
unilateral alternative or silently weakened requirement. Work already covered
by accepted decisions can be prepared independently.

Keep one product repository, PostgreSQL, the existing durable jobs/Cleanup
handler and separate API/Admin UI/Auth UI/CLI images. Do not introduce a
broker, new database, shared package or workspace manager. Do not modify the
C#, Android or MeloAmp repositories. Do not use the real NAS/library, existing
development volumes or production accounts for implementation tests.

The external example directory was read only for the preceding evaluation.
Implementation tests use repository-local synthetic copies. This plan grants
no write or import authority over that directory.

### 1.1 Governing decisions

| Record | Role in this plan | State at plan creation |
|---|---|---|
| [Distribution ADR 0003](../adr/0003-single-repository-consolidation.md) | One repository and authoritative contract, separate runtimes | Accepted |
| [API ADR 0001](../adr/api/0001-canonical-catalog.md) | Canonical Track identities and deduplication | Accepted direction |
| [API ADR 0002](../adr/api/0002-headless-services-and-storage-boundary.md) | Metadata-only database and API/storage boundary | Accepted direction |
| [API ADR 0005](../adr/api/0005-query-and-user-state.md) | MQL, requesting listener, permanent portability | Accepted direction |
| [API ADR 0008](../adr/api/0008-reporting-by-design.md) | Listening facts, historical counts and privacy | Accepted direction |
| [API ADR 0009](../adr/api/0009-browser-session-boundary.md) and [0011](../adr/api/0011-session-refresh.md) | Browser session, CSRF and refresh boundary | Accepted direction |
| [API ADR 0010](../adr/api/0010-ecosystem-versioning.md) | Additive v1 changes and release-version rules | Accepted |
| [API ADR 0013](../adr/api/0013-mql-engine-as-built.md) | Evidence of the current grammar, fields and cursor; preserve that behavior | Proposed as-built reconstruction |
| [API ADR 0014](../adr/api/0014-dynamic-playlist-definitions-and-authority.md) | Definition, scope, lifecycle and compatibility choices | Proposed |
| [API ADR 0015](../adr/api/0015-bounded-dynamic-playlist-evaluations.md) | Materialized evaluations, ordering and resource limits | Proposed |
| [API ADR 0016](../adr/api/0016-community-rating-membership.md) | Opt-in community rating existence and revocation | Proposed |
| [API ADR 0017](../adr/api/0017-dynamic-playlist-interchange.md) | Native JSON, legacy conversion, import and snapshots | Proposed |
| [Distribution ADR 0005](../adr/0005-dynamic-playlist-management.md) | Full Admin UI and ecosystem delivery | Proposed |

These proposals refine existing decisions; none silently supersedes an upstream
record. The earlier illustrative aggregate.rating_count expression is replaced
in this proposal by the smaller Boolean community.has_rating field. It was
never an implemented or accepted Rust field.

### 1.2 Source baseline and known gaps

The evaluation on 2026-12-05 inspected actual source, not only S4's VERIFIED
labels. Reconfirm these observations before implementation:

| Surface | Existing implementation | Work still required |
|---|---|---|
| api/src/mql/{mod,parser,compile}.rs | mql/1 predicate grammar, 18 fields, parameterized account injection, title-key pages | Community field/metadata and reusable bounded sort planning |
| api/migrations/0052_playlists.sql; api/src/store/playlists.rs | Static/concert/dynamic definitions, owner mutation, revisions, retirement | Policy, active state, catalog management and metadata-only reads |
| api/src/http/api/playlists.rs | Dynamic native detail evaluates saved MQL | Shared sessions; dedicated import currently rejects dynamic kinds even with empty entries |
| api/src/store/portability.rs | Separate user-state import can create dynamic definitions | Preserve new policy/state fields; do not import consent or catalog authority |
| cli/src/{mql,playlist}.rs | Query validation/preview and playlist commands | Explicit lifecycle/policy options; snapshot currently aliases definition export |
| admin-ui/src/api/endpoints.ts | Playlist list wrapper used by Shares | Full playlist/MQL management wrappers and screens |
| admin-ui/src/app/{router,navigation}.tsx/.ts | No Dynamic Playlist routes or navigation | New authorized Library route family and workflow coverage |
| api/src/compat/{subsonic,jellyfin}.rs | Playlist readers use stored entries | Dynamic definitions currently yield no entries; call shared evaluation |

The current maximum numbered migration observed is 0078. Allocate forward
migrations from the next free number when DP-01 begins; never overwrite or
renumber concurrent work. The logical migration groups in section 4 determine
their order. Existing as-built records and historical evidence keep their
original claims; add new evidence instead of rewriting history.

## 2. Required user-visible behavior

1. A catalog administrator can create, inspect, validate, preview, edit,
   duplicate, activate, deactivate, retire, import and export catalog Dynamic
   Playlists. Another effective catalog administrator can maintain the same
   catalog template.
2. The current user can perform the same actions on personal definitions.
   Other users' public personal definitions are read-only and copyable.
   Private personal definitions are never exposed by catalog administration.
3. Public personalized definitions evaluate with the viewing listener's
   preferences/history. Publishing a query never publishes its author's
   private facts.
4. A definition contains MQL source and an explicit result policy. It has no
   manually editable Track entry list. Editing evaluated results requires an
   explicit static snapshot conversion.
5. Inactive definitions retain their identity, metadata and artwork. They are
   absent from ordinary listener discovery and cannot start saved
   evaluations. Management can inspect, edit, export, draft-preview and
   reactivate them. Delete retires the identity; it is distinct from inactive.
6. Random membership is stable across one evaluation's pages. New evaluation
   is an explicit action. The configured maximum applies to the complete
   evaluation, not each page.
7. JSON definition export round-trips MQL/version/policy/state/visibility.
   Evaluated snapshot export captures ordered canonical Tracks as a static
   artifact. Names, buttons and downloaded formats distinguish the two.
8. Import shows validation, conversions, warnings, destination scope, duplicate
   behavior and proposed changes before an explicit apply. An error never
   creates an empty or partially rewritten definition.
9. OpenSubsonic and Jellyfin show populated dynamic playlists using the same
   requesting account and selection semantics as native evaluation.
10. All forms and actions work in light/dark themes, with keyboard operation,
    actionable loading/empty/error states and narrow layouts.

### 2.1 Exact conversion of the supplied examples

External input location: /mnt/fileserver_melodee/playlists/dynamic.
There are three JSON files and one .legacy-csharp.bak per file. Backups are
historical inputs, not a second set of playlists to import.

| Source basename / legacy ID | Legacy or draft predicate | Native title and MQL | Result policy and state |
|---|---|---|---|
| users-starred-songs.json / d2d78711-bd46-46a3-8c6d-c9633ee300bc | us."UserId" = %userId% and us."IsStarred"; starred:true | Your Favorite Tracks; preference.favorite = true | random, maxTracks=100, active, public |
| users-rated-songs.json / 0c9047e1-a886-4089-ab61-fa7c31bf668d | us."UserId" = %userId% and us."Rating" > 0; rating:>0 | Your Rated Tracks; preference.rating > 0 | random, maxTracks=100, active, public |
| rated-songs.json / 0e56d606-8b8f-4f29-b724-f9aab42634f2 | us."Rating" > 0; anyRating:>0 | Rated Tracks; community.has_rating = true | random, maxTracks=100, active, public; opt-in population acknowledgement |

Copy native descriptions as follows: “Tracks you have favorited (starred).”,
“Tracks you have rated.” and “Tracks participating listeners have rated.”
Preview shows the source text and these specific example normalizations.
Arbitrary user titles/descriptions are never globally search-and-replaced.

The native source version is mql/1. The external schemaVersion=2 wrapper is
not mql/2 and is not the Rust definition interchange schema. Neither draft
colon aliases nor raw SQL are added to the ordinary Rust grammar.

Add a fourth synthetic example, not falsely described as an existing NAS file:
Your Top Played Tracks; MQL history.play_count > 0; play_count_desc;
maxTracks=100; private and inactive by default. Its count is qualified
current-account plays only. Historical C# summaries remain separate.

## 3. Fixed definition and authorization contract

### 3.1 Fields, defaults and validation

| Field | Type and rule | Existing records / compatibility |
|---|---|---|
| kind | dynamic for all new feature operations | Static/concert behavior unchanged |
| managementScope | personal or catalog; immutable after creation | Backfill personal; native creates personal, admin creates catalog |
| title | Trim outer whitespace; 1–200 Unicode characters | Keep existing playlist limit; no Track-title limit substitution |
| description | Null or at most 2,000 Unicode characters; preserve content | Omission keeps, explicit null clears on update |
| visibility | private or public | Existing meaning retained; new UI defaults private |
| isActive | Boolean; default true at legacy/native compatibility boundary | UI explicitly sends false on a new draft; legacy imports preserve supplied state |
| mqlVersion | mql/1; unsupported value is a validation error | Existing storage already records mql/1 |
| mqlQuery | Nonempty predicate; current UTF-8 byte/AST/depth/list/string bounds | No SELECT, ORDER BY, LIMIT or account selector |
| resultPolicy | Object: order plus maxTracks; reject unknown keys and null in new definition format | Null/absent on old persisted/native definitions keeps legacy evaluation |
| resultPolicy.order | title_asc, title_desc, random, play_count_desc, last_played_desc, rating_desc | Fixed allowlist; UI defaults random |
| resultPolicy.maxTracks | Integer 1–1,000 inclusive; no float, zero, negative or silent clamp | UI defaults 100; independent of pageSize |
| revision | Positive integer; mandatory for every update/state/delete | Existing 409 revision_conflict retained |
| ownerId / createdBy | Server assigned from actual creator; never imported as authority | Catalog scope uses live capability rather than creator exclusivity |
| permissions | Server-derived Boolean edit/delete/activate/evaluate/export/copy/artwork permissions | Account capability intersected with credential scope and resource access |

New DTO fields are additive. Preserve legacy request omission semantics,
including description's absent/null distinction. Reject policy fields for
static/concert definitions. Do not accept managementScope on an update.
Changing scope uses Copy to a newly created definition.

Native create with omitted resultPolicy remains supported. The UI identifies
these records as “Legacy result policy”; management offers an explicit upgrade
save with a displayed cap. New session endpoints return
409 result_policy_required until an explicit bounded policy is saved.
Do not silently backfill a cap or alter legacy native detail pagination.

### 3.2 Access matrix

“Catalog admin” below means effective admin_catalog authority and the appropriate
catalog.admin.read/write scope for automation. Possessing only a capability
name in a browser or a listener-scoped automation credential is insufficient.

| Resource / action | Personal owner | Other authenticated listener | Catalog admin |
|---|---|---|---|
| Active private personal read/evaluate | Yes | 404 | Only if also owner |
| Active public personal read/evaluate/export definition | Yes | Yes, own evaluation context | Yes, own evaluation context |
| Personal edit/active/delete | Yes via native routes | No | Only if owner, via native routes |
| Inactive personal management metadata/export/draft preview | Owner only | 404 | Only if owner |
| Active public catalog read/evaluate/export definition | Any authenticated caller | Yes | Yes |
| Private catalog metadata/evaluate | Only with catalog authority | 404 | Yes |
| Catalog create/edit/active/delete/import | Via admin routes with catalog authority | No | Yes, regardless of original creator |
| Inactive catalog management metadata/export/draft preview | Only with catalog authority | 404 | Yes |
| Retired definition read/reactivate/evaluate | 404 | 404 | 404; audit/receipt metadata remains bounded |
| Evaluation page/export/delete | Creating account only, plus current resource authorization | 404 | No access to another account's session |
| Change rating-sharing consent | Current account only | Current account only | Current account only; no targeting |

Admin list never enumerates other accounts' private personal definitions.
For a resource the actor cannot discover, return 404. A missing capability on
an administrative route returns 403 before parsing a protected body. Readable
public personal definitions return canEdit=false rather than pretending the
viewer owns them.

Private catalog definitions are a staff audience, not a new logical media
Library boundary. Playback still uses existing canonical Track authorization.
Public has no anonymous meaning. Existing anonymous share creation continues
to reject dynamic definitions; explicit static snapshots can use normal static
sharing policy.

### 3.3 Lifecycle and concurrency

- Definition update, activation and retirement lock the target row and compare
  revision in the same transaction as their write. Exactly one of two writes
  with the same expected revision succeeds.
- Active/inactive changes use an explicit desired Boolean. An already-equal
  state with the current revision is a no-op, preserving revision and avoiding
  duplicate audit effects. A stale expected revision is still a conflict.
- Each actual mutation increments revision once. Catalog operations audit
  records actor, resource, operation, before/after revisions and changed-field
  names. Do not record query text, source document or listener result IDs.
- Retirement preserves existing historical metadata and artwork retention
  behavior; it does not remove favorites, ratings, history or media. No new
  permanent hard-delete or undelete operation is introduced.
- Saved evaluation sessions bind definition revision. A later write is visible
  at the next page authorization check and returns a specific invalidation
  error. Do not keep an old query running after inactivation.

## 4. Storage and application-service design

### 4.1 Module ownership

Implement these responsibilities in the API application, not a new package:

| Files | Responsibility |
|---|---|
| api/src/playlist/mod.rs; definition.rs; authorization.rs | Typed policy, lifecycle operations, centralized resource/credential access |
| api/src/playlist/evaluation.rs | Dependency planning, capacity reservation, materialization, paging and invalidation |
| api/src/playlist/import.rs; export.rs | Strict interchange, legacy conversion, previews/apply and snapshot serialization |
| api/src/store/playlists.rs | Existing canonical playlist persistence, expanded metadata and revision writes |
| api/src/store/playlist_evaluations.rs | Session headers/items, quotas and bounded cleanup |
| api/src/store/playlist_imports.rs | Normalized import plans, source mappings, operation receipts |
| api/src/store/community_sharing.rs | Current-account consent and privacy epoch |
| api/src/mql/{parser,compile,mod}.rs | Additive field registry and safe predicate/order planning |
| api/src/http/api/dynamic_playlists.rs | Catalog administrative endpoints |
| api/src/http/api/playlist_evaluations.rs; playlist_definitions.rs | Native evaluation and interchange handlers |
| api/src/http/api/playlists.rs; listener.rs; mod.rs | Existing request compatibility, self-consent wiring and route/scope inventory |
| api/src/compat/{subsonic,jellyfin}.rs | Protocol translation only |
| api/src/job_handlers.rs; store/migrate.rs | Existing Cleanup integration and ordered migration embedding |

Names are fixed logical modules; if an equivalent module now exists because of
concurrent work, extend it and record the exact location rather than creating
a second implementation. Do not duplicate the authorization/evaluator code in
HTTP handlers.

### 4.2 Forward migration groups

Allocate the next free forward numbers for these groups, in this order. At the
observed baseline these would begin with 0079; the agent must inspect again
before allocation. New migrations and their runner embeddings land together.

**Definition metadata migration**

- playlist.management_scope TEXT NOT NULL DEFAULT 'personal', allowlisted to
  personal/catalog; enforce catalog only with kind=dynamic.
- playlist.is_active BOOLEAN NOT NULL DEFAULT true. Non-dynamic kinds must
  remain active because this change does not add a static/concert lifecycle.
- playlist.result_order TEXT NULL and playlist.result_max_tracks INTEGER NULL.
  Both null for legacy policy; both present for bounded dynamic policy.
  Check allowed orders and range 1–1,000. Non-dynamic rows keep both null.
- Index management_scope/kind/is_active/title_key/public_id for live management
  lists. Keep owner and public visibility indexes; justify query plans before
  adding redundant indexes.

**Evaluation migration**

- playlist_evaluation: internal key; unique public UUID; account_id; nullable
  playlist_id; saved revision or draft digest; normalized order/max_tracks;
  selection_mode; state (building/ready/failed); creation and fixed expiry;
  privacy_epoch nullable; result_count; has_more_matches; known_duration_ms;
  unknown_duration_count; normalized build-request digest; optional idempotency
  key. Store mql_version and draft_scope for reauthorization of an unsaved
  preview after capability revocation. Save the internal random seed as bounded
  text only for random sessions.
- playlist_evaluation_item: evaluation foreign key with delete cascade;
  ordinal from 1; unique occurrence UUID; captured canonical Track UUID;
  nullable Track foreign key; captured title and duration. Unique
  (evaluation,ordinal) and (evaluation,captured Track UUID). Never use the
  occurrence UUID as the Track UUID.
- playlist_evaluation_budget: singleton metadata row used only for short
  admission transactions. No lock is held on it while executing MQL.
- playlist_compat_binding: unique (account_id,playlist_id,selection_mode),
  pointing to one evaluation header with delete cascade. Both protocol adapters
  reuse this binding; begin-or-reuse is serialized in the short admission
  transaction. A building binding returns a retryable building response,
  never a second independently selected sequence.
- Header invalidation_reason is nullable, with the stable definition/privacy/
  catalog-change error code when invalidated. Ready headers cannot be paged
  after an invalidation marker is written.
- Index account/expiry, playlist/revision, expiry/state and evaluation/ordinal.
  Use scalar columns, not a serialized DTO, JSON upload or binary payload.

**Community privacy migration**

- account_playlist_rating_sharing: one row per account; opted_in Boolean
  default false; revision; updated_at. Missing row reads as false, revision 0.
  A first write requires revision 0 and inserts revision 1.
- playlist_privacy_epoch: singleton BIGINT revision seeded to 1.
- Reuse track_rating's Track/account indexes; add a supporting index only if
  EXPLAIN on the fixture and scale suite demonstrates the need.

**Interchange migration**

- dynamic_playlist_import_plan: unique public UUID; actor/account; destination
  scope; mode; source namespace/instance/reference; optional target; expected
  revision; normalized definition columns; semantic SHA-256 digest; warnings
  and required acknowledgement codes; created/expires/applied timestamps;
  state; applied target UUID/revision. Warnings may be bounded structured
  codes, never the raw file. Plan lifetime is 10 minutes.
- dynamic_playlist_source_map: unique (destination scope key, source
  namespace, source instance, source reference); target playlist identity and
  applied definition digest. Personal scope key includes the account UUID;
  catalog uses the installation catalog key. Preserve a retired target mapping
  as a tombstone, not an invitation to resurrect it.
- playlist_definition_receipt: actor, operation kind, idempotency key,
  semantic digest, result UUID, applied revision, acknowledgement codes and
  expiry; unique actor/operation/key. Retain seven days.
- Keep un-applied/expired plan metadata for at most 24 hours, then clean it.
  Applied effects/source mappings persist independently of disposable plans.

All checks use normalized metadata. Existing canonical merges/splits continue
to preserve listener state and static/concert occurrences. When a selected
canonical Track changes identity, the correction transaction marks affected
ready/building evaluations invalid; new evaluation resolves the survivor.
Do not rewrite selected items into duplicate canonical identities.

### 4.3 Shared service entry points

Provide typed operations for definition metadata/list/create/update/set-active/
retire, validate-definition, preview-draft, begin-saved-evaluation, read-page,
cancel-evaluation, export-definition, export-snapshot, preview-definition-import
and apply-definition-import. Authentication adapters construct an actor context
with current account, effective capabilities, scopes and transport. Clients
cannot construct a different listener context from request JSON.

Maintain the existing store helpers' transaction guarantees. Move resource
policy checks into reusable application operations rather than weakening
store ownership checks for every caller. Static/concert operations retain
their current owner semantics.

## 5. MQL, ordering, privacy and evaluation semantics

### 5.1 Grammar and registry

Keep the current mql/1 grammar, existing 18 field spellings, NULL behavior,
precedence and limits. Add community.has_rating as a non-null Boolean. Extend
registry records additively with scope (catalog/current_listener/community),
cost (indexed/related/aggregate) and supported comparison/sort metadata.
Expose these as data to the UI; SQL names never enter the registry.

Validation returns positioned errors and inferred scope/cost requirements.
It is pure validation and does not evaluate a query or create a session.
Only the import adapter recognizes legacy colon syntax. A normal query with
starred:true still fails usefully and may suggest preference.favorite = true.

Analyze field dependencies once per parsed program. Hydrate current-account
rating and qualified-history dimensions only when the predicate or sort needs
them. For history sorts, use a set-based current-account qualified-event
aggregation keyed by Track, not one full event scan per catalog Track. Keep
the caller's account bound by the server. EXISTS subqueries over Release,
credit, genre and community rating relations avoid duplicate weighting.

### 5.2 Fixed sort keys

| order | Primary key | Tie-breaker |
|---|---|---|
| title_asc | Canonical title_key ascending | Track UUID ascending |
| title_desc | Canonical title_key descending | Track UUID ascending |
| random | md5(bound seed concatenated with Track UUID text) ascending | Track UUID ascending |
| play_count_desc | Requesting account's qualified history.play_count descending; absent is 0 | title_key then Track UUID ascending |
| last_played_desc | Requesting account's qualified last-played instant descending, NULLS LAST | title_key then Track UUID ascending |
| rating_desc | Requesting account's 1–5 rating descending, NULLS LAST | title_key then Track UUID ascending |

Sort identifiers resolve through this allowlist. Values remain parameters.
Never concatenate a supplied SQL expression. Ordering alone does not add a
predicate: “top played” uses history.play_count > 0 when zero-play Tracks
should be absent.

### 5.3 Community consent and revocation

community.has_rating means at least one current positive rating by an active,
explicitly opted-in account. It does not mean the querying account has rated,
and it does not expose a count, identity or value. Defaults never opt anyone
in. Importing a favorite, rating, account preference or definition cannot
change consent. No user-targeting parameter or administrator bypass exists.

GET /api/v1/listener/community-sharing returns
shareRatingsWithCommunity, revision and updatedAtMillis. PUT accepts the
desired Boolean and expected revision; absence/first write uses revision 0.
The resource is current-account only, uses listener.read/write, and retains
browser origin/CSRF requirements. A repeated equal value with current revision
is a no-op. A stale revision returns 409 revision_conflict.

Consent writes and account active/disabled transitions lock the singleton
privacy-epoch row, apply the change and increment the epoch in one transaction.
They acquire the epoch lock before any relevant consent/account-row lock.
Evaluation construction/page reads acquire a shared epoch lock before their
community-dependent read. Use the same lock order everywhere to prevent
deadlocks. Consent/status writes are rare; rating/play writes do not contend
on this epoch.

After revocation commits, subsequent page/export requests for an older
community-dependent session return 409 evaluation_privacy_changed. A request
already authorized and assembled before that commit is not retroactively
withdrawn. Client refresh starts a new evaluation explicitly. No stale result
cache may bypass the check.

### 5.4 Session construction and paging

1. Authenticate and authorize the source. Validate revision, active state,
   version, bounded policy and evaluation mode. Draft preview requires
   management authority and never activates or saves the draft.
2. Reserve a building header in a short transaction under the budget lock.
   Check account and global live/stored bounds. Reuse the same request's
   session when an optional Idempotency-Key and matching digest already exist;
   a conflicting digest returns idempotency_conflict.
3. In a new repeatable-read transaction, acquire locks in this order:
   privacy epoch for shared read if needed, saved playlist for shared read,
   then evaluation header for update. Recheck the header, current access and
   source revision after reservation. Never hold a header lock while waiting
   for a playlist lock: definition writes lock the playlist before invalidating
   its headers. Draft sessions recheck their stored draft_scope authority.
4. Parse and compile with bound account, policy and server-generated seed.
   Apply automatic exclusions only for mode=automatic. Fetch no more than
   maxTracks+1 candidates. Deduplicate before sort and cap. Insert the first
   maxTracks as contiguous occurrences and mark the header ready atomically.
   Never expose a building/failed session as a successful empty result.
5. Freeze membership, captured title/duration and order. Response resultCount
   is the capped number of items; hasMoreMatches states whether the extra
   candidate existed. knownDurationMillis plus unknownDurationCount describe
   coverage; do not represent unknown duration as a known zero.
6. Return evaluationId, sourcePlaylistId/revision or draftDigest, evaluatedAt,
   expiresAt, mode, appliedPolicy, resultCount, hasMoreMatches, items and
   nextCursor. Each item has occurrenceId, ordinal, trackId, title,
   durationMillis and available. Hydrate existing Track preview context in
   one bounded batch for the visible page, not one request/query per Track.
7. Cursor is opaque base64url JSON with version=1, evaluationId and afterOrdinal.
   Maximum encoded length 512 bytes; decode strictly and reject extra keys,
   malformed IDs, negative/out-of-range ordinals and a mismatched session.
   Cursor data is position only, not authorization; no custom cryptographic
   token is needed. Page size is 1–100, default 25. It can vary between reads
   without changing membership or ordering.
8. Every page checks caller ownership, current source authorization, active/
   retired state, saved revision, expiry, correction invalidation and relevant
   privacy epoch before reading items. Do not treat a valid UUID or cursor as
   a grant. Owner cancellation removes the session and items transactionally.
9. A temporarily unavailable or retired Track remains at its ordinal with
   available=false. Metadata edits do not reorder the session. A canonical
   redirect/merge that could collapse identities invalidates the session;
   a new evaluation is required. New catalog membership and private preference
   changes affect new sessions, not existing membership.

Use a clock abstraction in unit/service tests; do not sleep 15 minutes.
Store enough metadata for ready sessions to survive API restart. Failed
reservation/build cleanup must be safe after a process crash.

### 5.5 Fixed bounds and errors

| Resource | Bound / response |
|---|---|
| MQL source / AST / depth / list / string | Existing 2,000 UTF-8 bytes / 100 / 8 / 100 / 200 characters |
| Evaluation size / page | 1–1,000 Tracks; default UI 100 / 1–100 items, default 25 |
| Evaluation lifetime | 15 minutes from reservation; never sliding |
| Live evaluations | 5 per account; 200 globally; building and ready both count |
| Stored evaluation headers | 10 per account; 400 globally, including expired/failed headers |
| Candidate SQL / complete build / page read | 3 seconds / 5 seconds / 1 second |
| Import input | 256 KiB UTF-8, one JSON object, nesting at most 16 |
| Import plans | 10-minute apply lifetime; maximum 5 pending per actor, 200 globally |
| Import plan/receipt retention | 24 hours / 7 days; source mappings persist |
| Administrative listing | Page 1–100, default 25; search at most 200 characters |
| Cleanup batch | At most 20 evaluation headers or import plans per transaction; repeat within existing job budget |

Use PostgreSQL transaction-local statement_timeout and cancellation with
rollback; return 503 evaluation_timeout without partial items. A hard storage
quota that cannot be reclaimed returns 503 evaluation_storage_busy. Live
quota exhaustion returns 429 evaluation_limit with Retry-After. An expired
session/plan returns 410 evaluation_expired/import_plan_expired while its
authorized tombstone metadata exists; after cleanup it returns 404.

Other stable codes: invalid_mql, invalid_result_policy, unsupported_mql_version,
result_policy_required, playlist_inactive, revision_conflict,
evaluation_definition_changed, evaluation_privacy_changed,
evaluation_catalog_changed, invalid_cursor, autoplay_disabled,
unsupported_legacy_predicate, unsupported_legacy_order, unsupported_user_scope,
import_source_conflict, import_acknowledgement_required, idempotency_conflict.
Use the existing error envelope and request ID. Do not return SQL or sensitive
query/result data in error logs. Response cache policy is private, no-store.

### 5.6 Compatibility behavior

Existing MQL execute and legacy title cursors keep their current semantics.
New explicit session endpoints provide ordering and stable traversal. Native
detail for an explicit-policy dynamic definition uses the shared evaluator;
add evaluationId/expiresAt/policy metadata to its evaluated response. First
page starts a session; continuation uses that evaluation cursor. A title-key
cursor supplied to a policy-backed definition returns invalid_cursor rather
than mixing the two protocols.

Legacy policy-null definitions continue their existing native detail path.
The Admin UI shows their limitation and an explicit upgrade action. Protocol
adapters return an actionable “result policy required” failure for those
definitions instead of returning an empty playlist or silently capping them.
The upgraded examples do not use this legacy path.

## 6. HTTP and generated contract work

The following is a proposed additive contract to implement in DP-04/05.
These routes do not exist merely because they appear in this document. Publish
them in the sole authoritative artifact together with functioning handlers.
Use the exact operation IDs below so generated consumers and tests agree.

### 6.1 Definition and lifecycle endpoints

| Method / route | operationId | Contract |
|---|---|---|
| GET /api/v1/admin/dynamic-playlists | adminListDynamicPlaylists | Catalog-scope management list, including inactive when requested |
| POST /api/v1/admin/dynamic-playlists | adminCreateDynamicPlaylist | Create catalog definition; Idempotency-Key required |
| GET /api/v1/admin/dynamic-playlists/{playlist_id} | adminGetDynamicPlaylist | Metadata/permissions only; never implicitly executes MQL |
| PUT /api/v1/admin/dynamic-playlists/{playlist_id} | adminUpdateDynamicPlaylist | Full editable fields plus expected revision; catalog only |
| PUT /api/v1/admin/dynamic-playlists/{playlist_id}/active | adminSetDynamicPlaylistActive | revision and isActive; explicit state, catalog only |
| DELETE /api/v1/admin/dynamic-playlists/{playlist_id}?revision= | adminDeleteDynamicPlaylist | Retirement; 204 on success, revision conflict otherwise |
| GET /api/v1/playlists/definitions | listDynamicPlaylistDefinitions | Personal definitions visible to caller; view=mine/shared |
| POST /api/v1/playlists/definitions | createDynamicPlaylistDefinition | Create personal definition; Idempotency-Key required |
| GET /api/v1/playlists/{playlist_id}/metadata | getPlaylistMetadata | Readable definition metadata/permissions without evaluation |
| PUT /api/v1/playlists/{playlist_id}/active | setDynamicPlaylistActive | Personal owner state change |
| Existing PUT/DELETE /api/v1/playlists/{playlist_id} | Keep existing IDs | Personal edits/retirement; forbid catalog mutation through these routes |
| GET/PUT /api/v1/listener/community-sharing | getCommunityPlaylistSharing / setCommunityPlaylistSharing | Current-account consent with revision guard |

Admin list query: q, state=active/inactive/all (default all), visibility
private/public, order (saved result order), listSort=title_asc/updated_desc
(default title_asc), limit and cursor. All filters combine with AND. q performs
case-insensitive literal substring matching of title/description, escaping LIKE
metacharacters. Blank q means no search. Never search or expose private query
source as part of list filtering.

Native definitions list adds view=mine/shared: mine is current-owned personal
dynamic definitions; shared is other accounts' active public personal dynamic
definitions. Default mine. It uses the same query rules except shared cannot
request inactive/private records. Existing generic playlist list behavior and
UUID cursor remain unchanged. Static/concert playlists are outside these new
definition lists.

Return items and nextCursor. New list cursors contain version, sort-position
and a normalized-filter digest; reject mismatched filters. Do not invent an
exact catalog-wide totalCount. Page size defaults 25, maximum 100.

New definition metadata DTO requires id, ownerId, managementScope, title,
description, kind, visibility, isActive, mqlVersion, mqlQuery, resultPolicy
(nullable only for legacy records), revision, updatedAtMillis, artworkUrl and
permissions. permissions names are canEdit, canDelete, canActivate,
canEvaluate, canPreviewDraft, canExportDefinition, canExportSnapshot, canCopy
and canManageArtwork. A snapshot permission means permission to create one's
own evaluation and export it, never another account's snapshot.

New create body is the editable definition fields, without id/owner/scope/
permissions. The route fixes scope. Idempotency-Key is a UUID string generated
once per create attempt. Return 201 {playlistId, revision, replayed:false};
an identical replay returns 200 with the recorded result and replayed:true.
The client then reads current metadata; receipt revision is the originally
applied revision, not a promise that no later edits occurred. Conflicting
reuse returns 409 idempotency_conflict. Reauthorize before replay; never
resurrect a retired target. Existing POST /playlists retains its current
response and omission semantics for old consumers.

Updates return the updated metadata DTO; new administrative PUT requires the
complete editable definition fields, including description=null to clear.
Existing personal PUT keeps its partial-update semantics. State change body
is only {revision,isActive}. A null policy cannot be written through a new
definition operation; retaining a legacy policy-null definition without upgrade
is allowed only through the existing personal compatibility endpoint.

### 6.2 Preview and evaluation endpoints

| Method / route | operationId | Purpose |
|---|---|---|
| POST /api/v1/admin/dynamic-playlists/preview | adminPreviewDynamicPlaylist | Evaluate unsaved catalog draft, catalog.admin.read |
| POST /api/v1/playlists/preview | previewDynamicPlaylist | Evaluate current-owned/unsaved personal draft, listener.read |
| POST /api/v1/playlists/{playlist_id}/evaluations | createPlaylistEvaluation | Begin saved bounded evaluation for current listener |
| GET /api/v1/playlist-evaluations/{evaluation_id} | getPlaylistEvaluation | Read one ordered page |
| DELETE /api/v1/playlist-evaluations/{evaluation_id} | deletePlaylistEvaluation | Cancel caller's transient evaluation; idempotent 204 for caller's known expired session |
| GET /api/v1/playlist-evaluations/{evaluation_id}/snapshot | exportPlaylistEvaluationSnapshot | Serialize the complete bounded ordered static snapshot |

Begin body: {revision, mode:"explicit"|"automatic", pageSize:25}; mode and
pageSize may be omitted to use defaults. Idempotency-Key is optional and used
by the UI/CLI for network retries. Draft preview body contains definition
fields, mode and pageSize; it never accepts a listener account ID.
Page GET uses pageSize and cursor. Snapshot export revalidates the session
and source before sending headers. JSON only; export is at most 1,000 entries.
Do not start an unbounded background export or stream unauthorized partial data.

Return evaluation metadata from section 5.4. Use a distinct
PlaylistEvaluationPage schema so Track occurrence, availability and duration
coverage are explicit. Existing Track DTOs and static entries are not
reinterpreted in place.

All saved evaluation operations require listener.read, plus resource audience
authority. Reading a private catalog template also requires effective
catalog.admin.read for automation; the handler verifies the additional scope
and live capability. Session cancellation is transient read-session management
and requires listener.read, not permission to edit the playlist.

### 6.3 Definition import/export endpoints

| Method / route | operationId | Purpose |
|---|---|---|
| GET /api/v1/playlists/{playlist_id}/definition?revision= | exportDynamicPlaylistDefinition | Readable active public/personal definition export |
| GET /api/v1/admin/dynamic-playlists/{playlist_id}/definition?revision= | adminExportDynamicPlaylistDefinition | Catalog management export, including inactive |
| POST /api/v1/playlists/definition-imports/preview | previewDynamicPlaylistImport | Preview personal definition import |
| POST /api/v1/playlists/definition-imports/{plan_id}/apply | applyDynamicPlaylistImport | Apply current actor's personal plan |
| POST /api/v1/admin/dynamic-playlists/imports/preview | adminPreviewDynamicPlaylistImport | Preview catalog definition import |
| POST /api/v1/admin/dynamic-playlists/imports/{plan_id}/apply | adminApplyDynamicPlaylistImport | Apply current actor's catalog plan |

Personal owners can export inactive definitions through their definition
export route; the ordinary-audience hiding rule still applies to everyone else.
Export's expected revision is optional; when supplied, stale revision is 409.
An inactive management preview returns a draft evaluation session labeled
draft and cannot be confused with beginning a saved active evaluation.

Import preview accepts {document, mode, targetPlaylistId?, revision?,
sourceOverride?}. document is a JSON object. sourceOverride supplies the
explicit source namespace/instance for a legacy file, never owner/grants.
mode defaults create; replace requires target ID and revision; copy never
takes a source mapping. Reject surplus identity/authority fields.

Preview returns planId, expiresAtMillis, normalizedDefinition, source,
decision=create/noop/conflict/replace/copy, differences, warnings, errors,
requiredAcknowledgements, target metadata/revision and canApply. A syntactically
valid document with semantic errors returns a structured 200 preview with
canApply=false; it has no durable applicable plan. Malformed JSON/size bounds
are 400/413. Apply requires {acknowledgements:[code]} and Idempotency-Key,
rechecks actor/target/revision/source mapping/expiry, and returns the receipt
{playlistId,revision,replayed}. Unacknowledged required changes are 409.
An all-or-nothing transaction writes definition, mapping, audit and receipt.

### 6.4 Scope, discovery and compatibility requirements

- Explicitly classify all new routes in automation_scope_for and the
  administrative capability inventory. Preview/evaluation POST operations are
  semantic reads: classify them before broad write-prefix rules. Personal
  import preview requires listener.write because it prepares an import; admin
  import preview requires catalog.admin.write. No preview grants apply rights.
- Admin route gating occurs before body extraction. Add the new route family
  to the actual middleware capability check and generated policy inventories,
  not just an endpoint-local check. Effective scopes must be checked alongside
  live capabilities; require_capability by itself is not a scope ceiling.
- Add an optional dynamicPlaylists object to capabilities describing definition/
  snapshot schema versions, supported orders, maxTracks, maxPageSize and
  evaluationTtlSeconds. It describes feature availability, never account
  authority. Principal and resource permissions remain authoritative.
- Add registry scope/cost/sort metadata and optional validation inferredScopes
  without changing current successful validation/error fields.
- Preserve existing /playlists/import static/concert modes, legacy export
  default, legacy MQL execute, existing preference DTO behavior and static/
  concert repeated occurrences. Add a definition-only dynamic create branch
  to existing /playlists/import when entries is empty and complete native
  definition metadata is supplied; nonempty entries still fail. Delegate it
  to the same validator/create service and existing import receipt boundary.
  It does not accept C# SQL, source-map replacement or catalog authority.
- Extend personal user-state export/import with optional dynamic policy and
  active fields. Historical documents lacking them retain legacy defaults.
  Import always creates personal definitions, never imports catalog scope or
  consent, and never increases account authority.
- No code changes here publish an API version. At the first functional
  contract increment apply the next additive API MINOR under ADR 0010
  (1.2.0 if the source is still 1.1.0). Reconcile concurrent version changes
  mechanically; do not reset a version or create tags. Keep component/product
  version declarations consistent through the existing version tooling.

### 6.5 Generation commands

Edit only api/openapi/v1/openapi.json as contract authority. Update its
provenance and semantic compatibility evidence using the existing scripts.
Run from the repository root:

    make contracts-generate
    make contracts-generate
    make contracts-check
    make versions

Capture tracked digests after the first generation; the second generation
must produce identical generated bytes. Existing owner changes may already
be present, so do not equate a generally dirty Git tree with generator drift.
Never hand-edit vendored artifacts, generated bindings, generated operation
matrices or website component content.

## 7. JSON interchange and legacy conversion

### 7.1 Native definition document

The complete portable schema is melodee-dynamic-playlist/1. Required fields:
schema, source, title, description, kind, visibility, isActive, mqlVersion,
mqlQuery and resultPolicy. source requires namespace, instance and id,
each a nonempty string no longer than 200 characters. Native export uses the
existing portability source-instance computation; extract its current helper
for reuse rather than inventing a second installation identity scheme.

Export a definition resembling:

    {
      "schema": "melodee-dynamic-playlist/1",
      "source": {
        "namespace": "melodee",
        "instance": "<existing server instance identifier>",
        "id": "<source playlist UUID>"
      },
      "title": "Your Favorite Tracks",
      "description": "Tracks you have favorited (starred).",
      "kind": "dynamic",
      "visibility": "public",
      "isActive": true,
      "mqlVersion": "mql/1",
      "mqlQuery": "preference.favorite = true",
      "resultPolicy": { "order": "random", "maxTracks": 100 }
    }

The placeholders above are explanatory, not fixture UUIDs. Native export of
a legacy policy-null definition returns 409 result_policy_required; management
can still inspect its metadata and choose an explicit upgrade. Existing
legacy export remains available and is not relabeled as the new schema.

No entries, destination managementScope, ownerId, createdBy, permissions,
tokens, account-targeting IDs or consent fields are allowed in the new native
definition schema. Unknown fields and duplicate JSON keys are errors, including
duplicate nested keys. Bound UTF-8 bytes/depth before expensive processing.
Document object property ordering is irrelevant; array ordering remains
meaningful. Compute the semantic digest from a fixed normalized serde struct
including route-fixed scope, source, normalized definition, mode, target and
expected revision; do not hash an unspecified map iteration order.

### 7.2 Converted example documents

These three documents fix the target source semantics. Their source.instance
is a synthetic fixture name; the real importer requires the operator to supply
the source installation namespace explicitly. The source UUID is only a
mapping key, never a requested native identity.

    {
      "schema": "melodee-dynamic-playlist/1",
      "source": {
        "namespace": "legacy-csharp",
        "instance": "dynamic-playlist-example-fixture",
        "id": "d2d78711-bd46-46a3-8c6d-c9633ee300bc"
      },
      "title": "Your Favorite Tracks",
      "description": "Tracks you have favorited (starred).",
      "kind": "dynamic",
      "visibility": "public",
      "isActive": true,
      "mqlVersion": "mql/1",
      "mqlQuery": "preference.favorite = true",
      "resultPolicy": { "order": "random", "maxTracks": 100 }
    }

    {
      "schema": "melodee-dynamic-playlist/1",
      "source": {
        "namespace": "legacy-csharp",
        "instance": "dynamic-playlist-example-fixture",
        "id": "0c9047e1-a886-4089-ab61-fa7c31bf668d"
      },
      "title": "Your Rated Tracks",
      "description": "Tracks you have rated.",
      "kind": "dynamic",
      "visibility": "public",
      "isActive": true,
      "mqlVersion": "mql/1",
      "mqlQuery": "preference.rating > 0",
      "resultPolicy": { "order": "random", "maxTracks": 100 }
    }

    {
      "schema": "melodee-dynamic-playlist/1",
      "source": {
        "namespace": "legacy-csharp",
        "instance": "dynamic-playlist-example-fixture",
        "id": "0e56d606-8b8f-4f29-b724-f9aab42634f2"
      },
      "title": "Rated Tracks",
      "description": "Tracks participating listeners have rated.",
      "kind": "dynamic",
      "visibility": "public",
      "isActive": true,
      "mqlVersion": "mql/1",
      "mqlQuery": "community.has_rating = true",
      "resultPolicy": { "order": "random", "maxTracks": 100 }
    }

Importing the original community SQL/draft expression requires the
community_ratings_opt_in_only acknowledgement. Native documents already using
the explicit community field do not acquire consent on anyone's behalf.
Show its documented population in the native import review as information.

### 7.3 Historical adapter rules

Recognize original legacy keys id, isEnabled, name, comment, isPublic,
forUserId, songSelectionWhere, songSelectionOrder and songLimit. Recognize
draft wrapper keys schemaVersion=2, id, isEnabled, name, comment, isPublic,
forUserId, entityType, mqlQuery, orderBy and songLimit. Reject mixed SQL and
draft-query sources rather than choosing precedence.

| Source field | Exact handling |
|---|---|
| id | Parse legacy UUID, normalize case, retain in source mapping |
| name/comment | Map to title/description; show the three explicit vocabulary conversions |
| isEnabled | Map to isActive; missing required legacy Boolean is an error |
| isPublic | Map true to public, false to private |
| forUserId | Null/absent supported; non-null is unsupported_user_scope with mapping guidance; never interpret a foreign account UUID as the caller |
| entityType | Draft songs or tracks accepted as external vocabulary; other entities rejected |
| songLimit | Require integer 1–1,000; missing legacy limit proposes 100 with required default_result_policy acknowledgement; never silently clamp |
| songSelectionOrder / orderBy | Random()/RANDOM() or random, ignoring surrounding whitespace and case, maps to random; missing defaults random with displayed conversion |
| predicate | Only the three SQL token sequences and three draft aliases in section 2.1; native mql/1 text may be validated as native |

SQL recognition tokenizes the small approved forms: us."UserId" =
%userId% AND us."Rating" > 0; us."UserId" = %userId% AND us."IsStarred";
and us."Rating" > 0. Ignore whitespace and keyword case; keep quoted
identifier spelling and approved operators exact. No parentheses, SQL comments,
semicolons, additional joins, functions, alternate aliases or reversed clauses
are accepted. Return unsupported_legacy_predicate with a field/range and an
instruction to author equivalent MQL manually. Never send SQL to PostgreSQL,
even during a preview.

Draft aliases are exact recognized expressions after outer-whitespace removal,
with case-insensitive historical field names: starred:true, rating:>0 and
anyRating:>0. They are not a general colon-language parser. Arbitrary quoted
native MQL is validated through the real parser after wrapper conversion.

Original .legacy-csharp.bak filenames are not discovered/imported automatically.
There is no NAS watcher or live definition filesystem directory in this design.
Upload/paste and CLI file import are the supported source mechanisms.

### 7.4 Import conflicts, replay and retention

- create with an unmapped source creates one identity/mapping. Identical
  mapped content produces decision=noop and the existing result. Changed
  mapped content is import_source_conflict, with explicit Replace or Copy
  options; it never overwrites automatically.
- replace requires an editable target, expected revision and compatible
  source mapping. Lock target and source mapping in one transaction; a
  concurrent replace has one winner. Preview becoming stale is 409.
- copy creates a new identity, preserves provenance in the receipt, and does
  not steal or overwrite a source mapping. Replaying the same apply key does
  not create another copy.
- A source mapping to a retired target is a conflict; only explicit Copy can
  create a new identity. It does not reactivate or reassign the tombstone.
- Preview is not apply authorization. Apply rechecks effective authority,
  actor/plan binding, acknowledgements, digest, expiry and revisions.
- A lost apply response can be retried with the same key and normalized
  request. Reusing a key for a different plan/digest is a conflict.
- Do not retain or log raw uploaded bytes, absolute browser/CLI paths or
  private export payloads. A normalized MQL definition is semantic metadata.

### 7.5 Evaluated snapshot format and import

Use schema=melodee-playlist-snapshot/1 and kind=static. Include source playlist
namespace/instance/id/revision, evaluationId, evaluatedAtMillis,
exportedAtMillis, selectionMode, resultPolicy and entries. Each entry has
occurrenceId, ordinal, available and a Track reference:
namespace/instance/id, captured title, optional current primary Artist/Release
descriptions and typed external identity hints where available. Missing hints
are explicit; they do not turn a title into sufficient identity evidence.
Capture all items from the same ready evaluation in order.

The snapshot records membership/time, not a promise that media remains
available. A missing Track remains an unresolved/unavailable occurrence.
Snapshot export never starts a fresh shuffle and never silently truncates to
the first page. It does not include another listener's preferences or a
query creator's private data.

Extend CLI playlist import with a structural adapter from this envelope into
the existing server user-state preview/reconciliation workflow. Preserve
namespaced references and occurrence order. Cross-instance Track resolution
and unresolved persistence remain on the server. Only create-static import is
offered for a snapshot in this feature; no append/replace against a partially
resolved target. Repeated static occurrences remain distinct.

The Dynamic Playlist import page detects a snapshot and explains that it is a
static result artifact; it must not silently create a dynamic definition or
re-execute provenance. Direct the operator to the documented CLI snapshot
import command. Building a general static/concert playlist administration UI
is outside this feature.

## 8. Admin UI specification

### 8.1 Routes, navigation and files

Add a Dynamic Playlists leaf to the existing Library group, requiring
admin_catalog at the route boundary. Mount paths below the existing /admin
base; do not create a new top-level route family or authentication mechanism.

| Application-relative route | Screen |
|---|---|
| /library/playlists | Catalog/My/Shared definition list |
| /library/playlists/new?scope=catalog or personal | New definition form |
| /library/playlists/import?scope=catalog or personal | JSON import review/apply |
| /library/playlists/{playlistId} | Definition detail and evaluated result preview |
| /library/playlists/{playlistId}/edit | Revision-bound editor |

Use these new feature files under admin-ui/src/features/playlists:
DynamicPlaylistsPage.tsx, DynamicPlaylistDetailPage.tsx,
DynamicPlaylistEditorPage.tsx, DynamicPlaylistImportPage.tsx,
DynamicPlaylistForm.tsx, MqlEditor.tsx, PlaylistEvaluationPanel.tsx,
PlaylistExportDialog.tsx and CommunityRatingSharingDialog.tsx.
Add a small usePlaylistEvaluation hook for lifecycle/cancellation and stale
responses. Keep form state and transport adapters separate; do not install a
new editor/state-management library.

Extend src/api/endpoints.ts and src/api/types.ts with generated schema aliases
and typed operations; use existing transport/response validation. Regenerate
schema.d.ts and validators instead of editing them. Add lazy routes,
navigation labels and capability tests. Extend the component design kit's
screen-inventory.json, SCREEN-SPEC.md, ACCEPTANCE.md and IMPLEMENTATION.md so
the old “playlist editing deferred without authorization” assumption no longer
contradicts this authorized scope.

Preserve AuthBoundary and AdminAccessBoundary behavior. All data requests,
including registry discovery and draft preview, start only after successful
session/administrative authorization. Unknown/unauthorized routes must not
briefly render a list or cached definition.

### 8.2 List screen

- Tabs: Catalog templates (default), My playlists, Shared with me. Catalog
  uses admin list. My/shared use native definitions list. Server filters
  determine results; do not download all definitions and filter locally.
- Header actions: New playlist, Import JSON, and My rating sharing. New
  defaults to the selected editable scope; Shared defaults Copy/New personal.
- Filters: title/description search, active/inactive/all, private/public and
  saved order. Shared hides unsupported inactive/private controls. Reset cursor
  when any filter changes. Debounce search 300 ms, abort superseded reads.
- Columns: title with artwork thumbnail, management scope/owner attribution,
  visibility, active badge, query scope badge, order, maximum Tracks, updated
  time and actions. Show “Legacy policy” where no explicit policy exists.
  Never display stored entryCount=0 as the dynamic result count.
- Server sort controls: title ascending or updated descending. Cursor
  Previous/Next uses the existing bounded navigation pattern; preserve safe
  q/state/visibility/order/listSort/view query state.
- Row actions derive from server permissions: View, Edit, Duplicate,
  Activate/Deactivate, Export definition, Export snapshot, Manage cover and
  Delete. A snapshot action starts an evaluation review; it is not an empty
  definition download. An inactive row offers draft preview, not Play.
- Empty states distinguish no definitions, no filter matches, inactive-only
  and service failure. An empty catalog offers New and Import; no-match offers
  Clear filters. Never issue an evaluation per row to populate counts.
- Desktop table and narrow stacked cards use the same data/actions. Support
  320, 768, 1280 and 1920 CSS-pixel widths without page overflow.

### 8.3 New/edit form and MQL assistance

Fields in order: title, description, management scope, visibility, active state,
MQL version/source, ordering and maximum Tracks. Scope is editable only on
New/Copy. Default new values: catalog scope, private, inactive, mql/1, random,
100. Personal tab chooses personal scope. Do not prefill a query silently:
require a nonempty query or a deliberate template selection.

Offer four explicit template buttons: My favorites, My rated Tracks, Community
rated Tracks and My top played Tracks. They insert the exact predicates/policies
in section 2.1 and explain scope. Replacing a nonempty source requires an
explicit local confirmation so the current draft is not lost.

MQL editor is a labeled monospace textarea with registry field picker,
operator help, examples and positioned diagnostics. Field picker inserts text
at the selection/caret and does not parse arbitrary MQL. Show current-listener/
community/catalog badges and NULL semantics from server metadata. Convert
server UTF-8 byte spans to JavaScript string offsets safely for diagnostics;
test combining marks, emoji, non-Latin text and escaped quotes.

Validation: local required/length/numeric checks for immediate feedback; server
MQL validation after 400 ms idle, on explicit Validate and before Save. Abort/
discard stale responses by draft sequence. A prior valid response never
authorizes a later edited query. API mutation performs validation again.
No validation request may save, activate or create an evaluation.

Buttons: Validate, Preview, Save inactive/Save changes, and Cancel. When the
active checkbox is selected, name the action Save and activate. Enabling an
existing inactive definition prompts an explicit activation confirmation with
title, visibility, listener/community scope, order and cap.

Save is allowed after successful server validation of the current draft; an
empty evaluated result is not an error and preview is not mandatory. Save
pending disables duplicate submissions and keeps the draft in memory. A lost
create response retries the same key; never generate a new key automatically.
Any edit after successful creation begins an update at the returned revision.

On revision_conflict, keep the local draft, fetch current server metadata and
show differences. Offer Reload server version or Reapply my draft to the
reviewed current revision. Never blind-retry an overwrite. A removed resource
offers Copy draft to new playlist. Scope changes require Copy.

Warn before in-app navigation or browser unload with unsaved work using the
existing router-compatible pattern. Keep drafts only in component memory; no
localStorage, sessionStorage, URL, console log or analytics payload. Session
expiry clears sensitive state and follows the existing Auth UI handoff.

### 8.4 Detail and evaluation panel

Show source metadata, active/visibility/scope badges, revision, MQL/version,
ordering/cap, creation attribution and effective actions. Fetch metadata first;
do not execute the query merely to display the definition.

Provide a Preview results action for active saved definitions and Preview
unsaved/inactive draft where authorized. Show “Evaluated for your account” and
the community population explanation whenever relevant. The mode selector
defaults Explicit selection; an optional “Apply my automatic playback
exclusions” control requests automatic mode. Explain that random order alone
does not apply genre/dislike exclusions.

The result panel shows resultCount, cap, hasMoreMatches, evaluation/expiry
times, duration coverage, applied mode and an ordered paged Track list with
ordinal, title, visible Artist/Release context and availability. Reuse existing
TrackPreview for a deliberate selected Track preview; do not create a full
listener player, queue engine or fake play count. Fetch visible-page context
in the returned batch; no per-row network enrichment.

Next/Previous use the same evaluation ID. Refresh results cancels the old
session and explicitly begins another; for random order label it “New
shuffle”. On expiry/definition/privacy/canonical invalidation keep the
explanation and require Refresh. Do not automatically shuffle behind the
user's back. Unmount/draft change/session logout cancels the owned transient
evaluation where possible and always aborts pending browser reads.

An empty community result explains that only opted-in active accounts
contribute; it must not suggest “no one has rated anything.” A zero-match
personal query explains the current listener context. A legacy policy prompts
an explicit upgrade editor instead of an empty Track table.

### 8.5 Import, export, duplicate, lifecycle and artwork

**Import.** Accept one .json file or pasted UTF-8 JSON, maximum 256 KiB.
File-extension checks are assistance; the API validates contents. Show source
format/identity, converted MQL, policy, visibility, active state, destination
scope, changes and required acknowledgements. The original filename is an
untrusted display basename; never send a browser-local absolute path.

Selecting another file or editing pasted content invalidates the current plan
and Apply button. Apply uses the displayed plan and one stable idempotency key.
If the plan expires, preserve the input in memory and offer Re-preview.
Source conflict offers explicitly named Replace with reviewed revision, or
Import as copy. Show per-field unsupported SQL/scope/policy errors; do not
enable Apply on partial conversion. Success navigates to the actual returned
identity and refreshes authoritative metadata.

**Definition export.** Download the new definition schema after checking
revision. Preserve source identity, MQL/version, visibility, active state and
policy. Filename is a sanitized title plus .dynamic-playlist.json; use a
bounded ASCII fallback if necessary. Remove control characters/path separators
and revoke object URLs after use. Do not expose raw server filesystem paths.

**Snapshot export.** Export from the displayed current account's evaluation.
If none exists, offer Evaluate then export, showing mode/cap first. If invalid,
require a new evaluation. Filename ends .playlist-snapshot.json. Clearly label
“Static snapshot of N evaluated Tracks”; never call the old definition export.
Exporting never writes a new static playlist unless the operator separately
uses the documented import command.

**Duplicate.** Open New with “Copy of <title>”, source/description/query/policy
copied, current chosen scope, private and inactive. Do not reuse source
mapping, original owner, consent or native identity. Show defaults before
save. Noneditable readable public definitions support this action.

**Deactivate.** Confirmation explains that the definition stays editable and
disappears from listener discovery; existing sessions fail their next read.
Send explicit false and displayed revision. Do not remove the row locally
until the authoritative response arrives.

**Delete.** Confirmation names the definition and explains retirement versus
inactivation; provide Deactivate as an alternative. Require an explicit
confirm button, send revision and handle conflicts. It does not delete Track
files or listener state. Success returns to the filtered list and removes
cached metadata/evaluation state for that identity.

**Artwork.** Reuse OwnerArtworkPanel and the existing playlist artwork
inventory/upload/retirement operations. Apply the same personal/catalog
resource authority before upload/replace/retire. Catalog administrators can
maintain catalog covers; possessing admin_catalog alone does not expose
another user's private personal cover. Validate images with the existing
pipeline. No binary upload is stored in a definition/import plan/database.
Definition JSON excludes image bytes and explains that cross-instance cover
transfer is separate.

**Rating-sharing control.** My rating sharing opens a current-account dialog
explaining that opt-in contributes whether Tracks have ratings, without
sharing identity/value/count. Default unchecked. Explicit consent Save uses
the self-service resource revision and cannot target another account.
Withdrawal shows that community results/evaluations may change. Do not combine
this control with importing a playlist or preselect it during community import.

### 8.6 Browser state, security and accessibility

Reuse the existing transport for cookie refresh, CSRF and API error handling.
Do not handle credentials in these screens. Public query definitions and
private personalized result sets have separate authorization and cache keys.
Cancel all pending operations and clear result caches on logout/revocation.

New routes remain under /library, already a continuation family. The selected
scope/view and new list filters must be added to both byte-identical
continuation-contract query allowlists only when required. Never permit raw
MQL, JSON input, preview data, account targeting or import plan content in a
continuation. Keep generic IDs bounded and validate plan/evaluation access on
the server. Run the cross-app continuation drift check if shared files change.

Associate every form field with a label/error. Validation summaries are
announced via aria-live and link to the source field. Do not announce on every
keystroke. Move focus into dialogs, restore focus on close, support Escape
for cancellation and keyboard access to row actions. Do not rely on badge
color alone. Test both themes and reduced-motion behavior with existing
Operations tokens; no new visual system.

## 9. CLI and compatibility adapters

### 9.1 CLI additions

Extend cli/src/playlist.rs, mql.rs and listener.rs. Reuse upstream definitions,
not a local grammar/evaluator. Use the existing authenticated transport,
scope discovery, private-file output and exit conventions.

| Workflow | Required command behavior |
|---|---|
| Create/edit | Existing create/update gain --order, --max-tracks and --active true/false; --scope personal/catalog routes authority explicitly |
| List/show | Add scope/view/state filters; show metadata without evaluating unless requested |
| Activate/deactivate | playlist activate ID --revision N and playlist deactivate ID --revision N set explicit state |
| Validate/preview | Preserve mql validate/preview; add playlist preview ID or --file draft with mode/page size; drafts validated by server |
| Definition export | playlist export ID --format definition --revision N --out FILE selects the new schema; existing default legacy export unchanged |
| Snapshot export | playlist snapshot ID --evaluation ID --out FILE exports that session; without --evaluation, explicitly build one at current revision and report its mode/cap |
| Definition import | playlist import FILE --format definition --scope personal/catalog --mode create/replace/copy --preview prints plan; separate --plan ID --apply with supplied idempotency key and acknowledgement flags |
| Static snapshot import | playlist import FILE --format snapshot --mode create --preview/--plan/--apply delegates namespaced resolution to user-state API |
| Consent | listener community-sharing show; listener community-sharing set true/false --revision N affects current account only |

Preserve current import flags for the old melodee-playlist/1 static/concert
path. Do not silently reinterpret an existing script's --mode replace.
An explicit definition format uses new preview/apply semantics. For a legacy
file require --source-namespace and --source-instance.

Human output distinguishes metadata, validation, preview, applied import and
static snapshot. JSON stdout contains one structured result; progress/errors
remain stderr. No hidden prompts in scripts. Retain current local-input exit
4 and HTTP/auth/conflict mapping; --fail-on-invalid retains existing semantics.
Do not turn server invalid-query results into a successful “0 Tracks” report.
No raw credentials or private query/import bodies in diagnostics.

### 9.2 OpenSubsonic

getPlaylists includes eligible active dynamic definitions with correct name,
visibility and artwork. Do not create an evaluation session for every list row.
For a policy-backed dynamic definition, getPlaylist calls begin-or-reuse
evaluation in explicit mode for the authenticated compatibility account.
Reuse its ready evaluation while revision/access/privacy epoch/TTL remain valid;
partition lookup by actual account, source revision and mode.

The configured cap is at most 1,000, so getPlaylist can return the complete
bounded sequence through the service in one controlled operation. Derive
songCount and duration from evaluated membership, with protocol-compatible
handling of unknown duration; never use stored entryCount=0. Preserve native
Track IDs, coverArt mapping and current availability/stream authorization.

The OpenSubsonic playlist response requires songCount and duration; do not omit
them or invent an empty count. For the existing bounded 200-definition protocol
list, build one parameterized UNION ALL summary query over its dynamic rows.
Each branch uses the same predicate/order/cap planner, an ephemeral server seed
for random policy, and at most maxTracks candidates. Aggregate count and known
duration for that selected set, returning only summary rows. Share account
history inputs across branches. No evaluation header/items are created.
Static/concert summaries keep their existing path. This is one point-in-time
list projection; a later opened playlist may be a different evaluation.

Bound that SQL by the same three-second statement deadline and the complete
summary operation by five seconds. Fail explicitly on timeout; never return
zero, an incomplete success or launch one request per definition. Duration is
the floor of summed known milliseconds divided by 1,000; unknown durations
contribute no invented time and their coverage limitation is documented.
Measure three, 25 and 200-definition list scenarios in DP-09; a bounded timeout
under overload is separate from the normal-load latency acceptance.

The required attributes are documented in the upstream
[playlist response](https://opensubsonic.github.io/docs/responses/playlist/)
and [playlist-with-Tracks response](https://opensubsonic.github.io/docs/responses/playlistwithsongs/).
Historical protocol field names stay at the adapter boundary.

create/update entry mutations against a dynamic definition return a clear
protocol “operation not supported for a dynamic playlist” failure. Dynamic
membership cannot be manually appended/reordered. Do not create a shadow
static list to make mutation appear successful.

### 9.3 Jellyfin

Playlists listing/detail maps dynamic definitions to the same shared service.
Use StartIndex/Limit against a single bounded evaluation, not a fresh random
query per page. Cache the account/revision/mode lookup as normalized evaluation
metadata in PostgreSQL, not a global in-memory playlist cache. On expiry,
StartIndex=0 can begin a new evaluation; a nonzero continuation against an
expired/invalidated session returns a documented restart-required protocol
error. Never silently begin a different shuffle at a nonzero offset.

Return ChildCount/TotalRecordCount from the selected evaluation and preserve
order, current availability and Track identities. List ChildCount uses the
same bounded summary projection as OpenSubsonic; list endpoints do not
materialize evaluation sessions. Keep existing static/concert repeats and batched
reads unchanged. Dynamic entry mutations are rejected explicitly.

Compatibility evaluation error translation uses each adapter's established
error envelope, not native JSON pasted into it. Tests must verify current-account
favorites/ratings isolation, inactive hiding, private audience, consent
withdrawal, stable order, expiry, result limits and nonzero dynamic counts.

## 10. Synthetic fixtures and deterministic expected results

Create repository-local fixtures under api/tests/fixtures/dynamic_playlists,
with a README recording that the JSON shapes derive from public configuration
examples, not private listener exports or media. Include the three original
SQL definitions, three draft wrappers, three converted native definitions and
the synthetic top-played definition. Their legacy IDs are the three configuration
IDs in section 2.1. Do not copy NAS metadata, private paths or backups wholesale.

Build an isolated fixture with six canonical Tracks, T1–T6; T1 belongs to two
Releases and has primary plus featured credits. Use distinct punctuation/
Unicode-rich titles. T5 has the Christmas genre. T6 has unavailable preferred
media. Accounts A and B are active listeners; C and D are catalog admins;
E is an ordinary unrelated listener. All identities/media are synthetic.

Set A favorites={T1,T3}; B favorites={T2}. Set A ratings={T1:5,T2:2};
B ratings={T2:4,T4:5}. No rating/favorite implies the other. Set qualified
play events A={T1:3,T2:1,T3:2}, B={T4:7}; add A's unqualified/prefetch events
for T6 and an imported cumulative summary of 999 plays for T4.
Those extra facts must not affect qualified top-played order.

| Scenario | Exact expected membership/order |
|---|---|
| A opens public My favorites | T1,T3, each once |
| B opens the same definition | T2 only |
| E opens it with no favorites | Empty, valid evaluation |
| A opens My rated | T1,T2 |
| B opens My rated | T2,T4 |
| Neither account opts into community sharing | Community rated empty |
| Only A opts in | Community rated T1,T2 |
| Both opt in | Community rated T1,T2,T4, with T2 once |
| A withdraws consent | New community evaluation T2,T4; old community pages fail privacy epoch check |
| B disabled while both had opted in | New community evaluation T1,T2; older community session invalid |
| A top-played explicit | T1,T3,T2, in that order; T4's imported 999 excluded |
| Explicit random includes Christmas matching predicate | T5 eligible unless the query itself excludes it |
| Automatic mode with A excluding Christmas/disliking T3 | T5/T3 removed before cap; explicit query is unaffected |
| Two Release memberships / multiple credits for T1 | T1 never duplicated or weighted twice |
| T6 selected before media loss | Occurrence retained, available=false |
| Selected Track canonical merge redirects into another selected Track | Old evaluation invalidated; fresh evaluation deduplicates |

Use a fixed injected seed in unit/integration tests to assert repeatable
ordering; production seeds remain server-generated. Do not assert that every
pair of random evaluations must differ: that is probabilistic and flaky.
Add a separate generated fixture with 250 matching canonical Tracks to prove
maxTracks=100 across four 25-item pages and hasMoreMatches=true. Traverse with
mixed page sizes too. No owner library or external provider is required.

## 11. Phase execution packets

Execute the phases in map order. Do not drop later packets after delivering
an editor. Each handoff records changed files, test IDs, literal gate results,
limitations and the exact next packet. A contract increment includes working
handlers and generated consumers in one reviewable change. No endpoint stubs.

### DP-00 — Design and execution baseline

**Status:** planning documented; new decisions not yet accepted.

1. Read current ADR indices and source. Obtain the owner's acceptance record
   for proposed API ADRs 0014–0017 and distribution ADR 0005. An agent must
   not change their state to Accepted on the owner's behalf.
2. Record accepted amendments in the ADR, index and this plan before changing
   behavior. Do not delegate alternative schema/privacy/shuffle choices to
   the implementation agent.
3. Capture source revision, dirty-tree exclusions, OpenAPI version/digest,
   migration maximum and current verification limitations.
4. Prepare the fixture/test inventory from sections 10 and 12. Reconcile
   QRY-04–06, PLY-05–06, A15–A17, A21 and A77 with the design kit.
5. Mark feature work planned without overwriting existing backend evidence
   or claiming product completion.

**Exit:** fixed decisions accepted or precisely recorded as pending. The
acceptance dependency does not stop this documentation deliverable.

### DP-01 — Definition model, lifecycle and authority

**Owned files:** section 4.2 migrations, runner, definition/authorization
application modules and expanded playlist store.

1. Allocate all four migration groups in their stated order. Include receipt
   storage needed by DP-04 create operations now, avoiding a DP-04/DP-05
   implementation dependency cycle. Later phases implement the services.
2. Add typed policy/scope/active fields and populated-old-row compatibility.
   Preserve static/concert behavior and existing personal ownership.
3. Implement the central actor/resource access helper, metadata-only detail,
   literal filtered/keyset lists and server permissions.
4. Implement personal/catalog create, revisioned update/set-active/retire,
   operation receipts and atomic audit effects. Scope remains immutable.
5. Apply the same resource policy to existing playlist artwork operations.
6. Include an invalidation reason in evaluation headers for later correction/
   revision/privacy invalidation. Do not require future HTTP handlers to test
   database constraints.

**Tests:** U01–U04; I01–I05, I22; regressions R01–R04.
**Exit:** migration over populated old data, one-winner concurrency, lifecycle
and the complete access matrix pass. Full API gate passes.

### DP-02 — MQL field and community privacy

**Owned files:** MQL parser/compiler/dependency analysis, community sharing
store, qualified history inputs and account-status transaction integration.

1. Add community.has_rating, scope/cost/sort registry metadata and safe EXISTS
   compilation. Preserve current fields, grammar, bounds and NULL behavior.
2. Implement consent compare-and-set and privacy-epoch writes. Account
   disable/re-enable uses the same lock order. Import never changes consent.
3. Add set-based current-account qualified history/rating inputs for sorts.
   Prove the imported 999-play summary is not added.
4. Add pure definition validation/inferred scopes and positioned diagnostics.
5. Update the MQL as-built drift note when behavior actually changes, retaining
   its historical baseline rather than claiming the field always existed.

**Tests:** U05–U10; I06–I09; regressions R05–R07.
**Exit:** exact personal/community memberships and qualified-count semantics
pass; epoch changes do not add per-play contention. Full API gate passes.

### DP-03 — Shared evaluation sessions

**Owned files:** evaluator/store, sort planner, canonical correction
invalidation and existing Cleanup integration.

1. Implement transactional capacity reservation and identical-build replay.
   Building headers have a computed deadline of created_at plus five seconds;
   abandoned builds can be reclaimed then, without waiting 15 minutes.
2. Materialize deduplicated candidates under repeatable read with fixed
   tie-breakers, maxTracks+1, capped counts and duration coverage.
3. Implement strict cursors, pages, current availability, source/revision/
   active/privacy checks, cancellation and specific invalidation errors.
4. Implement statement/whole-build deadlines, query cancellation, rollback and
   restart cleanup. Release the quota lock before expensive execution.
5. Add bounded Cleanup and hard stored-header enforcement. Ready sessions
   survive restart; expired data is inaccessible before physical GC.
6. Add stateless batched protocol summaries using the same candidate planner,
   without allocating sessions for list rows.
7. Invalidate selected affected sessions atomically during canonical
   merge/split/redirect; preserve static/concert repetitions.

**Tests:** U11–U18; I10–I18, I23–I25; R08.
**Exit:** 250 matches/cap 100 traverse exactly the frozen sequence; crash,
timeout, revocation, quota and restart paths are proven. Full API gate passes.

### DP-04 — Native/admin HTTP contracts

**Owned files:** real section 6.1/6.2 handlers, consent route, DTOs/errors/
discovery/scopes, compatible native detail, OpenAPI and generated consumers.

1. Wire application services and metadata-only reads. Add catalog capability
   checks before protected body extraction.
2. Classify semantic-read POST/evaluation DELETE before broad prefix rules;
   prove capability and automation-scope intersection.
3. Preserve old native create/list/MQL/export and policy-null behavior. New
   evaluated detail never mixes legacy and evaluation cursor families.
4. Add feature discovery, explicit permissions and all error/success schemas.
5. Apply the next additive API candidate MINOR under ADR 0010, reconciling the
   actual current version. Do not publish or tag.
6. Generate consumers twice and verify deterministic bytes. Publish no DP-05
   placeholder routes; DP-05 adds functioning interchange operations in a
   later atomic contract increment of the same unpublished feature candidate.

**Tests:** I19–I22; C01–C08; R01–R08. Validate serialized responses against the
authoritative schema and test anonymous/forbidden access.
**Exit:** working contract, runtime and generated clients agree. Full root
gate, including the complete API gate, passes.

### DP-05 — Definition and snapshot interchange

**Owned files:** strict native/legacy adapter, normalized plan/source-map/
receipt services, section 6.3 handlers, snapshot export and portability adapters.

1. Add the configuration fixtures and bounded duplicate-key/depth/UTF-8 parser.
   Tests must run without the NAS or C# checkout.
2. Implement normalized previews, required acknowledgement, source conflict,
   guarded all-or-nothing apply and stable idempotent replay.
3. Implement definition round-trip and complete session snapshot export.
   Exporting a displayed 25-item page still captures all 100 selected items.
4. Allow dedicated old /playlists/import dynamic create only with empty
   entries and validated metadata; preserve old static/concert import modes.
5. Extend personal user-state policy/state portability, excluding imported
   catalog authority and consent. Snapshot references use the existing server
   resolver and retain unresolved items.
6. Add working interchange contracts and regenerate every consumer together.
   Document native definition, C# definition, old export and static snapshot.
7. Enforce plan/receipt retention through Cleanup. Store no raw upload and
   introduce no live filesystem watcher.

**Tests:** U19–U26; I26–I32; C09–C12; R02–R07.
**Exit:** all supplied conversions, lossless native round-trip, replay,
conflict and cross-instance unresolved behavior pass. Full root gate passes.

### DP-06 — Admin UI discovery, list and detail

**Owned files:** typed endpoint adapters, lazy routes/navigation,
list/detail/evaluation components, design kit and authorized read tests.

1. Consume regenerated bindings and server permissions.
2. Implement all three tabs, server search/filter/sort, cursor navigation and
   truthful loading/empty/error/legacy states.
3. Implement metadata-first detail, explicit preview, mode, stable session
   paging, duration coverage, Refresh/New shuffle and cancellation.
4. Update screen inventory/specification/acceptance and route-operation maps.
   Use existing Operations layout/tokens/branding.
5. Test anonymous and non-catalog administrator direct entries, no protected
   reads before authorization, expiry/logout and cache clearing.

**Tests:** UI01–UI10; B01–B04; C01–C08.
**Exit:** authorized administrators discover and inspect actual backend data
in a disposable browser. Full Admin UI/root gates pass; mock-only success is
not real-browser evidence.

### DP-07 — Complete Admin UI management

**Owned files:** editor/MQL assistance, create/edit/copy/lifecycle, import/
export dialogs, artwork, consent and browser management scenarios.

1. Implement every section 8 workflow and fixed default, including Unicode
   diagnostic offsets and stale-validation protection.
2. Add conflict review, create/apply retry with stable keys, explicit
   activation/inactivation and retirement confirmation.
3. Add upload/paste conversion review, required acknowledgement, stale plans,
   Replace versus Copy and actionable unsupported-input errors.
4. Add distinct real definition/snapshot downloads and safe complete exports.
5. Reuse artwork policy/pipeline and implement current-account-only consent.
6. Add unsaved-work/focus/keyboard/accessibility/responsive/theme handling.
   If continuation keys change, update both byte-identical applications'
   copies and tests in the same change.
7. Document only actual screens and working workflows; every requested action
   must be reachable from real navigation.

**Tests:** UI11–UI25; B05–B12; DP-A11–DP-A15; continuation/CSRF/refresh regressions.
**Exit:** a real disposable browser performs all requested management actions,
including full export and state changes. Full Admin UI/root gates and
required browser checks pass.

### DP-08 — CLI and protocol parity

**Owned files:** CLI commands/adapters/tests, OpenSubsonic/Jellyfin integration,
snapshot import adapter, docs and generated operation inventory.

1. Implement section 9 command behavior without a local MQL evaluator.
2. Replace snapshot's legacy export alias with actual evaluation export;
   preserve complete ordered results and private file output.
3. Use the shared evaluator/summary planner in both adapters, partitioned by
   actual account, source revision, mode and privacy epoch.
4. Reject dynamic entry mutations explicitly; preserve static/concert repeats,
   batched reads and artwork.
5. Test credential/account/capability revocation while sessions still exist.
6. Record Android/MeloAmp adaptation and device-qualification requirements;
   do not modify their repositories here.

**Tests:** P01–P10; L01–L10; I23–I32; R01–R08.
**Exit:** A/B obtain their own matching results through native, CLI and both
protocols; interchange behavior agrees. Full API/CLI/root gates pass.

### DP-09 — Integrated verification and handoff

**Owned work:** actual stack/browser/protocol/scale verification, operational
evidence, documentation/status and final complete gate.

1. Run import→apply→A/B state→consent→preview/paging→full export→withdrawal→
   edit→deactivate/reactivate→restart→retire with exact fixture assertions.
2. Run new browser workflows in isolated same-origin HTTPS, both themes and
   required viewports, including failures and keyboard/accessibility.
3. Run section 13 scale/resource matrix; capture plans, latency, storage,
   Cleanup, cancellation and playback contention.
4. Inspect logs/audit/metric labels and actual schema/write paths for private
   payload leakage and prohibited binary storage.
5. Update real documentation, acceptance/validation/status/changelogs and
   integrity manifest before the final complete gate.
6. Verify deterministic generation and root gate against the final candidate.
   Required failures, gaps or ignored new tests block verification.
7. Keep unavailable retained-device/real-corpus qualification pending. It
   does not justify omitting implementation or synthetic verification.

**Exit:** mandatory behavior and scoped tests/gates have evidence. No commit,
push, tag, release, image publication, deployment or real import is authorized.

## 12. Mandatory test inventory

These tests are to be implemented with their phases. They are not represented
as written or executed by this documentation change. Use existing harnesses;
new mandatory suites must be registered with the full gate, run meaningful
tests and fail if absent or entirely ignored. Focus on observable behavior,
adversarial inputs and transaction/failure boundaries rather than mirroring
field assignments.

### 12.1 Pure unit tests

Place application tests beside the new modules and parser/compiler tests in
the existing MQL modules. Use injected clocks/seeds and controlled inputs.

| ID | Required case and expected result |
|---|---|
| U01 | Policy rejects unknown order, float/zero/negative/1,001 caps, half-null persistence and unknown native keys; all allowed orders validate |
| U02 | Unicode/prose normalization preserves content; title characters versus query UTF-8 bytes and description absent/null remain distinct |
| U03 | Pure access matrix covers owner, public audience, catalog capability/scope intersection, inactive/retired and copying |
| U04 | Old null-policy classification retains the legacy path without silently applying a cap/random default |
| U05 | Community Boolean uses normal grammar/types/precedence; personal fields retain NULL/type diagnostics; aliases rejected outside import |
| U06 | Registry asserts every expected name/type/nullability/scope/operator; no SQL or account selector exposed |
| U07 | Nested dependency analysis requests history/rating/community input only when predicate or sort requires it |
| U08 | Compiled personal/community/history queries bind caller/literals; adversarial title/order/seed cannot become SQL |
| U09 | Every sort has exact key order, NULLS LAST/zero-play behavior and canonical UUID tie-breakers |
| U10 | Consent revision/no-op/privacy-dependency rules are deterministic; no imported preference enables sharing |
| U11 | Same seed/canonical candidates yield same shuffle despite Release/credit multiplicity; hash-key ties use UUID |
| U12 | Cap-plus-one gives correct count/hasMoreMatches at zero, cap-1, cap, cap+1 and maximum |
| U13 | Strict cursors round-trip and reject malformed/oversized/extra-key/foreign-session/out-of-range values without panic |
| U14 | Variable page sizes concatenate to the frozen sequence without omissions or repeats |
| U15 | Fixed session expiry and five-second build deadline are boundary-correct and non-sliding with no sleeps |
| U16 | Building/failed/invalidated state never becomes successful empty results; cancellation rules are explicit |
| U17 | Duration aggregation distinguishes unknown, known zero and complete coverage; protocol-second conversion is deterministic |
| U18 | Automatic exclusions apply before cap; explicit random selection does not inherit automatic exclusions |
| U19 | Every SQL/draft fixture converts to exact section 7.2 fields/MQL/policy/state and required acknowledgement |
| U20 | Restricted SQL adapter rejects comments/semicolons/extra clauses/functions/aliases/quoted-identifier changes and targeting |
| U21 | Native/legacy JSON rejects duplicate nested keys, unsupported schema/entity, invalid UTF-8, excessive bytes/depth and mixed sources |
| U22 | Semantic digest ignores object-key order but includes normalized scope/source/query/policy/mode/target/revision |
| U23 | Import create/replace/copy/noop/conflict never treats foreign UUID as authority or resurrects a retired mapping |
| U24 | Definition round-trip preserves source/query/version/policy/state/visibility; image/authority/consent keys are rejected |
| U25 | Snapshot serializes the complete ordinal/occurrence sequence, namespaced hints and unavailable items without re-evaluation |
| U26 | Snapshot adapter preserves repetitions/unresolved foreign refs and never resolves from title alone |

### 12.2 Disposable database/application integration

Add api/tests/dynamic_playlists.rs for service/store transactions and use the
existing api_v1 suite for HTTP serialization. Add the new suite to the gate's
required disposable-database inventory with MELODEE_TEST_DATABASE_URL; a
missing disposable database is a coverage gap, not a pass.

| ID | Required case and expected result |
|---|---|
| I01 | Forward migration over populated old static/concert/dynamic data preserves entries, kinds, visibility, ownership and title-cursor behavior |
| I02 | C creates catalog template, D can maintain it with authority, A/E cannot; no admin access to another user's personal private definition |
| I03 | Concurrent edit/active/retire at one revision has one winner with atomic audit/revision effects |
| I04 | Inactive listener hiding, owner/admin metadata/export and draft preview; saved evaluation fails; retirement cannot reactivate |
| I05 | Scope/kind/policy constraints enforced by database as well as application |
| I06 | A/B favorites/ratings on the same public definitions equal section 10 sets and never use creator state |
| I07 | No-consent/A-only/both/withdrawn/disabled community cases return exact sets; multiply rated T2 appears once |
| I08 | Consent/status and epoch update atomically; first-write race has one winner; state import cannot consent |
| I09 | Qualified history sort excludes prefetch/unqualified events and 999-play historical summary; NULL order correct |
| I10 | 250 matches/cap 100 traverse exactly 100 unique items across four/mixed-size pages; T1 joins never weight it repeatedly |
| I11 | After construction, preference/catalog-membership changes preserve selection; a new evaluation reflects changes |
| I12 | Definition edit/deactivate/retire invalidates next page; reactivation does not revive old revision/session |
| I13 | Build/page/export race with consent withdrawal; requests after committed revocation reject stale community sessions |
| I14 | Restart retains ready results; abandoned building reservation reclaimed after five-second deadline |
| I15 | Concurrent reservations cannot exceed account/global live/physical bounds; quota lock not held across query execution |
| I16 | SQL timeout, HTTP cancellation and forced build error roll back partial rows and reclaim quota |
| I17 | Cleanup batch bound/expiry/receipt retention hold across interrupted and repeated runs; unexpired sessions remain |
| I18 | Media loss retains unavailable occurrence; canonical correction invalidates affected sessions without collapsing static repeats |
| I19 | Metadata/list allocates no evaluations; literal LIKE escaping works; list cursor binds filter/sort digest |
| I20 | Native detail accepts only correct cursor family for legacy versus policy-backed definitions |
| I21 | Resource/account/capability/scope revoke after session/plan creation is honored on next read/apply/export |
| I22 | Catalog artwork is administratively manageable while personal private artwork stays isolated |
| I23 | Existing MQL/title pagination and static/concert import/revision/repetition tests remain unchanged and passing |
| I24 | Evaluation owner independently checked; another account/admin with a copied UUID/cursor receives 404 |
| I25 | Protocol summary returns capped nonzero counts/duration without session allocations or N+1 HTTP requests |
| I26 | SQL/draft/native previews agree; semantic rejection writes no definition; missing acknowledgement blocks apply |
| I27 | Create/retry is one effect; same key/different digest conflicts; concurrent same-source import creates one identity |
| I28 | Stale replace/conflict/copy/tombstone policy correct; transaction error leaves no partial definition/map/audit/receipt |
| I29 | New native and old dedicated empty-entry dynamic import preserve policy/state; dynamic nonempty entries rejected |
| I30 | Snapshot export returns all 100 items from a 25-item page and checks source/session before sending headers |
| I31 | Cross-instance snapshot uses namespaced resolver and durable unresolved items; no title-only/foreign-UUID shortcut |
| I32 | Old/new user-state dynamic documents preserve intended personal policy/state; never import catalog grants, consent or inflated counts |

### 12.3 Contract and security cases

| ID | Required case and expected result |
|---|---|
| C01 | Every success/error/example validates against authoritative OpenAPI, including null policy and duration coverage |
| C02 | New routes/operation IDs appear once in runtime, contract and explicit scope/capability inventory |
| C03 | Read scopes cannot mutate; listener.write cannot manage catalog; catalog scope alone cannot impersonate a listener |
| C04 | Account capability and credential scope intersect; expired/revoked/disabled authentication rejected |
| C05 | Administrative denial occurs before protected body extraction and before UI protected reads |
| C06 | Cookie CSRF/Origin/HTTPS/refresh/continuation boundaries remain intact |
| C07 | Query/order/import/cursor injection-shaped input is data or a useful error, never executable SQL |
| C08 | Result/download no-store and logs/metrics/audits exclude raw MQL/imports/ratings/result IDs/credentials |
| C09 | Preview never authorizes another actor's apply; foreign/expired/replayed/conflicting plans have exact errors |
| C10 | Native authority/owner/consent fields rejected; legacy forUserId cannot widen access |
| C11 | Foreign source mappings and snapshot IDs cannot claim local private identity |
| C12 | Generation twice is deterministic; vendored bytes/provenance/bindings agree; old schemas are not silently redefined |

### 12.4 Admin UI unit/component tests

Use co-located Vitest/Testing Library tests for list/detail/editor/import,
evaluation/export/consent dialogs and continuation behavior.

| ID | Required case and expected result |
|---|---|
| UI01 | Navigation and route capabilities display correct Library leaf and reject unauthorized deep links |
| UI02 | Pending/anonymous/expired auth starts no registry/list/detail/preview request and exposes no shell |
| UI03 | Tabs call correct data sources; another user's public personal definition is read-only/copyable |
| UI04 | Search/filter/sort resets cursor and rejects stale aborted-response updates |
| UI05 | Loading/retry/no-definitions/no-match/inactive/legacy-policy states are truthful |
| UI06 | Metadata read does not evaluate; explicit preview binds current account |
| UI07 | Paging retains session/cursor; New shuffle starts one new evaluation |
| UI08 | Expiry/privacy/revision/correction invalidation requires explicit refresh, never hidden reshuffle |
| UI09 | Empty community result describes opt-in population; unknown duration is not known zero |
| UI10 | Logout/unmount/draft change cancels and clears state; Back does not restore stale private results |
| UI11 | New/Copy defaults private/inactive/random/100 and chosen scope; no identity/source-map takeover |
| UI12 | Unicode byte/character boundaries and diagnostic offsets match emoji/combining/non-Latin input |
| UI13 | Debounced validation ignores stale responses; modified source cannot save on a prior valid result |
| UI14 | Template replacement requires explicit choice; no local semantic MQL/SQL conversion |
| UI15 | Pending save prevents duplicates; retry retains key; conflict keeps draft and requires reviewed reapply |
| UI16 | Description clear/omission and immutable scope serialize correctly |
| UI17 | Active/inactive/delete send explicit desired state/revision and preserve authoritative state on error |
| UI18 | File/paste size/format/snapshot detection and field errors keep invalid Apply disabled |
| UI19 | Input edits invalidate plan; acknowledgement/expiry/Replace/Copy serialize exactly |
| UI20 | Apply retry stable key; conflicts are not success; returned identity drives metadata reload |
| UI21 | Definition/snapshot use distinct endpoints, complete results, safe filenames and object URL cleanup |
| UI22 | Artwork resource permissions and existing pipeline used; no image embedded in JSON |
| UI23 | Consent current-account only, not preselected by import; withdrawal/revision conflict handled |
| UI24 | Unsaved navigation, focus/restore, labels/summary/keyboard and reduced motion work |
| UI25 | Shared safe continuation keys agree; MQL/JSON/targeting data absent from URLs/persistent storage/logs |

### 12.5 Browser acceptance scenarios

Add admin-ui/tests/e2e/dynamic-playlists.spec.ts and an actual API-backed
counterpart under tests/integration using the established disposable runner.
A mocked API is not B05–B12 evidence.

| ID | Scenario and required result |
|---|---|
| B01 | Anonymous direct entry/reload list/new/import/detail/edit follows Auth UI handoff without shell/protected reads |
| B02 | Ordinary listener/admin without catalog authority sees standalone denial and no playlist data |
| B03 | Magic-link/passkey return, safe continuation, expiry/refresh/logout/Back preserve auth boundary |
| B04 | API unavailable/retry and invalid/external continuation never expose cached protected data |
| B05 | Create inactive private catalog template, validate/preview/save/edit/activate; a second authorized admin maintains it |
| B06 | Import each SQL/draft example with conversion/acknowledgement; retry makes no duplicate |
| B07 | A/B public personalized results equal expected sets; another user's private definition absent |
| B08 | Opt-in/withdrawal/stale results/inactive/reactivation produce correct membership and explanations |
| B09 | Download definition and full 100-Track snapshot from 25-item page; parse files and assert schemas/order/all entries |
| B10 | Conflict, invalid MQL/JSON, oversized file, stale plan, timeout/quota and revoke are recoverable truthful states |
| B11 | Copy, cover replacement, deactivate and retire synthetic definitions without deleting media/listener state |
| B12 | Both themes/320–1920px, keyboard-only workflows, 200% zoom and accessibility: no overflow or serious/critical axe findings |

Additional manual/visual checks: DP-A11 focus order/error announcement;
DP-A12 contrast/non-color state labels; DP-A13 narrow layout/200% zoom;
DP-A14 safe complete downloads; DP-A15 unsaved-draft cancellation/destructive
confirmation. The DP prefix distinguishes these from existing API A11–A15.

### 12.6 Protocol and CLI tests

| ID | Required case and expected result |
|---|---|
| P01 | OpenSubsonic lists/gets active dynamic names, capped nonzero counts, required duration and real entries |
| P02 | A/B on same public template get correct private favorite/rating membership |
| P03 | Inactive/private/retired/legacy-policy/expired-credential cases return correct protocol faults |
| P04 | Dynamic entry edits rejected; existing static repeats and coverArt unchanged |
| P05 | Jellyfin list/detail/StartIndex/Limit uses one selected sequence; counts match |
| P06 | Expired/invalidated nonzero continuation requires restart, not a fresh shuffle |
| P07 | Jellyfin A/B identity/scope/consent/active behavior agrees with native service |
| P08 | Both adapters reauthorize after credential/capability/account revoke despite retained sessions |
| P09 | Summary query is bounded/batched; timeout is explicit failure, not zero-count success |
| P10 | Required protocol attributes/fault envelopes serialize correctly in supported formats |
| L01 | Create/update/state/scope options send exact bodies while legacy command defaults remain compatible |
| L02 | Query validation/preview forwards source; no local parser or hidden external lookup |
| L03 | Definition preview/apply/ack/source/replace/copy use server plans and stable keys |
| L04 | Definition versus snapshot calls distinct operations and preserves complete ordered results |
| L05 | Snapshot import retains foreign/unresolved references and repeated occurrences via server resolver |
| L06 | Consent show/set uses current account and revision; no targeting flag |
| L07 | 401/403/409/410/429/503 and invalid query preserve machine code/exit conventions and stderr |
| L08 | File output private/bounded/atomic; broken pipe and Unicode path handling follow existing conventions |
| L09 | Diagnostics/stdout/fixtures leak no credential/private import/production path |
| L10 | Real disposable API create→preview→export→import→state→delete succeeds with correct authority |

### 12.7 Required regressions

R01 existing native create/list/detail/errors; R02 static/concert repetitions
and import modes; R03 revision/artwork behavior; R04 canonical merge/split
listener-state preservation; R05 parser bounds/types/NULL/injection; R06 old
user-state chronology/import/export; R07 qualified history versus summaries;
R08 existing deterministic title cursors and read-only MQL execute.

## 13. Performance, operational and failure qualification

Use synthetic catalogs of 40K, 150K and 600K canonical Tracks, repeated
memberships/credits, sparse/dense favorites/ratings and qualified history.
Extend api/src/bin/listener_benchmark.rs with policy/session/summary cases.
Never use the owner's NAS or real media for this evidence.

Fixed normal-load targets on the recorded reference host:

| Operation | p95 target / hard boundary |
|---|---|
| Definition/MQL validation | 50 ms / existing parser complexity bounds |
| Metadata/list without evaluation | 250 ms / bounded page, no N+1 |
| Build cap 100, favorites/ratings/title/random/top-played | 1,500 ms / SQL 3 s, whole build 5 s |
| Evaluation page 25 or 100 | 250 ms / whole page read 1 s |
| One bounded definition import preview/apply | 500 ms / no partial mutation |
| Complete snapshot cap 1,000 | 1,000 ms / bounded bytes and one source session |
| Three-definition protocol summary | 1,500 ms / SQL 3 s, whole summary 5 s |

After ten warmups, measure at least 100 operations per case and record median,
p95/max, cold observations separately, SQL plans, hardware, fixture density,
database rows/size, cache condition and concurrent load. Do not claim a
percentile from one run. Run 25/200-template protocol-list cases too, reporting
any budget failures; a bounded overload timeout is not normal-load success.

Repeat with ten concurrent synthetic playback streams and representative
ingestion/control work. Feature activity must not increase baseline stream
request p95 by more than 10% under the same recorded conditions. Inspect pool
occupancy, cancellations, Cleanup time and stored rows. Prove live and physical
session limits during simultaneous admission, not only sequential calls.

Enforce five pending import plans per actor/200 globally plus at most 20
stored plans per actor/1,000 globally until cleanup. Otherwise return
import_storage_busy instead of accumulating unchecked expired plans.
Advance an injected clock to test retention; do not run a 24-hour unit test.

If a budget fails, record exact query/cardinality/evidence and improve inside
the fixed architecture. Do not relax caps, omit cases, change counting,
introduce cross-account caches or add infrastructure. A necessary architecture
change follows an explicit ADR amendment. These numeric targets remain
proposed until the linked decisions are accepted.

Use controlled faults/barriers for termination during build/apply, database
failure, stale revisions, quota, media loss, account disable, consent
withdrawal and cancellation. Verify no partial definitions, orphan items,
duplicated mappings/effects or hidden destructive fallback.

## 14. Verification commands and documentation

These are implementation-phase requirements, not execution claims for this
planning change. Allocate unique disposable database/storage/project/HTTPS
port namespaces; a different port alone is insufficient isolation.

Targeted API iteration from its component directory:

    cargo test --locked --lib mql::
    bash scripts/dev-db.sh run --test dynamic_playlists
    bash scripts/dev-db.sh run --test api_v1

Use Admin UI's declared npm test script and the actual API-backed integration
runner with a locally built candidate API binary. Verify source/digest rather
than trusting a stale pinned path. For browser qualification use an isolated
same-origin HTTPS stack. Do not use the default owner's ./scripts/dev stack
or existing development volumes; extend the disposable harness if necessary.

Full completion checks from repository root:

    make contracts-generate
    make contracts-check
    make versions
    make -C api prechecks
    python3 admin-ui/scripts/do-prechecks.py
    python3 cli/scripts/do-prechecks.py
    npm --prefix auth-ui run gate
    make check

The root gate invokes component gates. Its recorded complete API/Admin/CLI
invocations satisfy the corresponding identical gate requirements; do not
rerun an unchanged complete gate immediately without a failure, new change or
unresolved concern. Required browser/HTTPS/accessibility/scale proofs run
separately; a local root pass is not their evidence. Run make check-ci only
with its Docker Compose/nginx prerequisites and report gaps literally.

Before the final gate for a phase, update:

- This phase map/ledger and evidence links with exact scope and next work.
- API query architecture, ACCEPTANCE.md, VALIDATION.md and implementation
  status as behavior changes. Preserve previous S4 backend evidence.
- API docs/mql.md, playlists.md, listener-state.md, public-sharing.md,
  user-state-portability.md and downstream-handoff.md.
- Admin UI documentation/design-kit inventory/screens/acceptance; CLI
  docs/README only when the commands work.
- Component changelogs and applicable ADR drift notes/indices. No rewriting
  old evidence as though new behavior existed earlier.
- API MANIFEST.sha256 for intentionally changed files/new records, using the
  canonical design/adr/api paths. Do not rehash unrelated failures to bless
  them or discard concurrent owner edits.
- Contract-generated consumers, operation inventories and website imports
  through the root generator, never by editing generated content.

Quote actual command, exit, literal RESULT, passed/failed/skipped/warning
counts, duration and all material warnings/gaps. Keep final raw reports in
temporary/ignored evidence paths. A tracked edit after a gate invalidates that
candidate's verdict and requires a final rerun. Never suppress a warning,
vulnerability, skipped mandatory test or failed gate.

### 14.1 Baseline verification blockers observed during planning

On 2026-12-05 the complete root command make check ran against this
documentation candidate and exited 2. Distribution checks passed (92 unit
tests, lint, secret scan, versions, contract drift, Compose rendering and
nginx/static checks). The full API gate passed: 36 checks, 35 passed, zero
failed, zero skipped checks, one fixture-hygiene warning; 90.0 seconds.
Within individual API suites, three pre-existing ignored tests remained
reported, one each in storage/database/ingest.

The final aggregate failure was:

    FAIL: component gate failed: auth-ui, cli

These are pre-existing baseline defects outside this documentation packet:

| Blocker | Actual evidence | Reproduction and owning repair |
|---|---|---|
| BASE-AUTH-01 | Auth UI gate stops at version:check: “release-metadata contract baseline differs from contract provenance” | npm --prefix auth-ui run version:check; reconcile release-metadata.json contract baseline with the reviewed authoritative/vendored contract and provenance, retaining version/compatibility policy |
| BASE-CLI-01 | CLI test generated_catalog_matches_the_pinned_contract_and_covers_admin_operations asserts 201; generated/pinned contract has 204. CLI gate: 17 checks, 16 passed, one failed; unit test result 38 passed, one failed, two ignored | cargo test --locked --manifest-path cli/Cargo.toml generated_catalog_matches_the_pinned_contract_and_covers_admin_operations; reconcile contract-derived assertions and actual scope inventory without weakening coverage, then rerun the full CLI/root gates |

The Auth UI metadata's contract SHA begins 7ec27e49; the authoritative/vendored
SHA begins a4a46e0c. This is a metadata agreement failure, not evidence of
permission to change contract bytes, supported API ranges or release status.
The CLI's generated catalog check itself passed with 204 operations and 90
administrative operations; a blind change to generated bindings is not the
repair.

The root command also invokes the Admin UI with --skip-e2e: its local result
was PASS with one gap, 129 unit tests passing, eight existing ESLint warnings
and source-rule review warnings. It is explicitly not complete browser
acceptance. CLI dependency-policy warnings and the three API ignored tests
were retained; none is new feature verification.

Do not mark any implementation phase VERIFIED while required gates fail.
Record repairs as separate authorized baseline work before a feature phase's
completion claim; preserve these literal historical results and attach new
evidence after repairs. This planning change does not modify Auth UI release
metadata, CLI test assertions, product code or quality-gate policy.

## 15. Phase ledger, completion and next action

All feature implementation/verification below is not started. Add evidence
only when the corresponding work and actual execution exist.

| Phase | Implementation | Automated verification | Qualification | Evidence / next action |
|---|---|---|---|---|
| DP-00 | Planning document and Proposed ADRs written | Validate this documentation change | Not applicable to planning | Owner acceptance of fixed proposals before governed implementation |
| DP-01 | Not started | Not started | Disposable migration/access proof required | Storage/definition/authority packet |
| DP-02 | Not started | Not started | Synthetic privacy/count proof required | MQL/consent/history packet |
| DP-03 | Not started | Not started | Scale/resource proof required | Shared evaluator packet |
| DP-04 | Not started | Not started | Real disposable HTTP proof required | Handlers/contracts/generation packet |
| DP-05 | Not started | Not started | Cross-instance synthetic rehearsal required | Interchange/conversion packet |
| DP-06 | Not started | Not started | Real disposable browser proof required | Navigation/list/detail packet |
| DP-07 | Not started | Not started | Browser/accessibility proof required | Complete management packet |
| DP-08 | Not started | Not started | Disposable CLI/protocol proof; retained devices external | Consumer packet |
| DP-09 | Not started | Not started | Owner corpus/device/production remains separate | Integrated evidence/handoff |

Feature implementation is complete only when DP-01–08 functionality exists
and DP-09 mandatory synthetic/contract/browser/protocol/scale verification
passes. Keep missing external device/corpus/production qualification pending;
it is not a reason to omit implementation or synthetic testing.

Final feature handoff must answer:

1. Can an authorized administrator find and perform every requested action
   through real screens, including inactive/active and distinct export modes?
2. Do supplied SQL/draft definitions convert to exact MQL, personalized scope,
   random ordering and a complete 100-Track cap?
3. Is community privacy explicit/acknowledged, consent self-service only and
   revocation effective on subsequent reads?
4. Can a queue/snapshot traverse one evaluation without accidental repeats,
   omissions, policy changes or first-page-only export?
5. Are personal/catalog/private/current-listener boundaries enforced through
   native, admin, CLI and protocol paths?
6. Are import replay/conflicts/retirement/cross-instance mappings explicit,
   lossless and recoverable?
7. Are required tests meaningful, registered and run with exact results, and
   are remaining defects/qualification limits recorded?

**Next implementation action:** complete DP-00's owner decision record, then
execute DP-01 against current source. No production import, publication,
deployment, commit or independent client-repository edit is authorized here.
