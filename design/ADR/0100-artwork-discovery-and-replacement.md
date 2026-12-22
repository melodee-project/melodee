---
id: ADR-0100
title: "Purpose-aware artwork discovery, durable requests and conditional publication"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
categories:
  - artwork
  - ingestion
  - providers
  - background-processing
  - api-contract
summary: "Artwork discovery is a purpose-aware, owner-scoped manager with durable requests, verified identity, provider adapters, conditional publication and independent recovery of valid local artwork during ingestion."
date_recorded: "2026-12-20"
date_proposed: "2026-12-20"
date_accepted: "2026-12-20"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction in the 2026-12-20 session to fully implement, integrate, test, document and audit the Melodee Artwork Manager from the five design/artwork-manager inputs, including ART-09 independent local artwork recovery."
status_authority: "Project owner"
status_reference: "Same direct owner instruction selecting the proposed PRD, addendum and detailed design as the implementation direction."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0054
  - ADR-0066
  - ADR-0096
related_adrs:
  - ADR-0008
  - ADR-0016
  - ADR-0049
  - ADR-0054
  - ADR-0064
  - ADR-0065
  - ADR-0066
  - ADR-0096
legacy_ids: []
qualification: "Owner-directed implementation in progress on the assigned branch. Automated manager, conditional-publication, provider-fixture and ART-09 handler tests were added; live provider qualification and full release qualification remain outstanding."
---

# ADR 0100 — Purpose-aware artwork discovery, durable requests and conditional publication

## 1. Context and problem statement

Melodee already stores one current primary plus additional artwork per owner,
generates delivery derivatives, and attaches conventional local covers and
legacy imagery during ingestion. That implementation treats most images as a
single front/other class, exposes explicit upload and URL fetch, and has no
durable artwork request, provider manager, replacement history or bulk
selection workflow.

The owner supplied a product requirements document, an inbound addendum with
ART-09, a detailed discovery/replacement design, phase prompts and a case
dataset. Local artwork can be missed when every Track is rejected, and an image
filename alone cannot establish whether it is a front, back, booklet, disc,
logo or technical analysis. Automatic work also needs the same owner lock and
expected-revision serialization as manual uploads, otherwise a lookup can
overwrite a later operator choice.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Owner can fill and replace missing Artist and Release artwork | [Melodee-Artwork-PRD.md](../../design/artwork-manager/Melodee-Artwork-PRD.md) | Purpose-aware durable requests and conditional publication |
| Local artwork is classified from filename plus directory and resolved identity | [Melodee-Artwork-Discovery-and-Replacement.md](../../design/artwork-manager/Melodee-Artwork-Discovery-and-Replacement.md) | Deterministic classifier; no filename-only ownership |
| Valid local artwork is recovered even when zero Tracks are accepted | [Melodee-Inbound-Artwork-Addendum.md](../../design/artwork-manager/Melodee-Inbound-Artwork-Addendum.md) | Recovery runs before audio outcome and stays independent of report/effects |
| Manual uploads always win and no stale replacement overwrites a new revision | PRD decision table and provider stop rules | Expected primary/additional revision is checked inside the owner lock transaction |
| Providers are configurable, disabled by default and never block ingestion/playback | PRD provider policy | Typed configuration, explicit modes, shared budgets and worker-only calls |
| Existing manual upload, URL fetch and owner-addressed delivery stay compatible | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md), [ADR-0096](0096-public-https-artwork-image-fetch.md) | Additive schema/API and a separate redirect policy for provider adapters |
| No binary objects enter PostgreSQL | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Originals and derivatives stay on Storage Volumes; provenance is scalar metadata |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep immediate synchronous lookups in ingestion/page handlers | No new durable model | Network calls enter ingestion/read paths; losing work on restart; races with manual uploads | Rejected |
| Put provider calls and selection logic in the browser | No worker change | Leaks credentials, bypasses server authorization/validation, cannot enforce shared budgets | Rejected |
| Add a separate artwork table and blob store | Clean conceptual separation | Duplicates derivative, delivery, retention and owner-lock plumbing; risks binary storage | Rejected |
| Extend the existing artwork pipeline with purpose, provenance, durable targets and conditional publication | Reuses storage, derivatives, locking and delivery; keeps `/api/v1` compatible | Requires additive migrations, job registration, admin API and careful lock ordering | Selected |
| Recover local artwork only after the audio report succeeds | Smallest handler change | Fails ART-09 for rejected audio, early returns and missing reports | Rejected |

## 4. Decision

1. **Purpose is separate from role.** Artwork rows carry a purpose
   (front, back, booklet, packaging, disc, label, matrix, artist portrait,
   artist logo, other or unknown) in addition to `primary`/`additional`.
2. **Local discovery is deterministic and context-aware.** A bounded,
   no-follow scan classifies conventional names, numbered band photographs,
   logos and directory/named-release context. Technical analysis and source
   provenance images are excluded. Unknown valid imagery is retained only as
   non-primary additional artwork for an unambiguous owner.
3. **ART-09 runs before audio effects.** After safe source description and
   before the audio pipeline can early-return, `IngestHandler` resolves active
   existing owners read-only, verifies and prepares local images, and publishes
   each independently with conditional expectations. It never creates catalog
   entities, changes audio dispositions/reviews, grants consumption or writes an
   audio receipt. Failures on one owner do not block the other.
4. **Durable work.** A batch/target model records trigger, scope, intent,
   expected primary/additional identity, reason, attempts, safe outcome and
   counters. The worker owns provider calls and target completion. Cancellation
   and a check inside the publication transaction stop pending changes without
   removing completed work.
5. **Conditional publication.** Fill, expected-primary replacement and
   expected-additional replacement are checked under the existing owner lock in
   the same transaction as retirement and insertion. A later manual upload
   changes the expected revision and makes an in-flight result stale.
6. **Provider manager.** Provider adapters return candidate references only.
   The manager enforces verified identity, mode (disabled/automatic/review),
   candidate bounds, decoded dimension/aspect floors, exclusions, owner locks,
   budgets, provenance and stop-on-first-success. Cover Art Archive, fanart.tv,
   TheAudioDB, verified Wikidata/Wikimedia Commons and review-only Brave
   configuration are represented; external providers are disabled by default.
7. **Ownership and visibility.** Artist and Release are independent owners.
   Artist Overview selection uses server-side discography membership and
   pagination; bulk cover work is separate from gallery replacement. Photo
   ownership must be unambiguous and is never copied to contributors.
8. **Nightly scheduling.** One idempotent `artwork_search` schedule checks a
   configured server-local minute and a durable one-batch-per-local-date guard.
   Preview performs no provider calls or artwork writes; run-now/pause/resume/
   cancel use the existing schedule and job controls.
9. **Transient review alternatives.** Review-only candidate references, image
   bytes and previews are held only in API process memory for at most 30
   minutes and are never written to PostgreSQL or managed storage. Explicit
   selection revalidates owner, purpose, identity evidence, current revision,
   lock, exclusions and review mode before conditional publication.

Existing manual upload and URL fetch behavior, delivery routes, additional
artwork retention and Track/Release identity are unchanged outside these
additive paths. Provider-specific redirects are bounded and do not relax the
manual URL-fetch policy.

## 5. Rationale

The existing artwork storage and owner-lock path already provide the safest
serialization point. Extending it preserves delivery and historical retention
instead of creating a parallel subsystem. Pulling provider work into durable
worker targets makes restart, cancellation, rate limits and retries explicit.
Running local recovery before the audio pipeline is the only point where every
rejected-Track path still has access to the source tree, while independent owner
resolution prevents rejected audio from fabricating catalog identity.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0100-C01 | Artwork purpose MUST be stored separately from role; a logo or additional image MUST NOT satisfy a missing portrait/front requirement. | V01 |
| ADR-0100-C02 | Local classification MUST use decoded validation and MUST exclude technical/provenance images from artwork; filename alone MUST NOT establish ownership. | V02 |
| ADR-0100-C03 | ART-09 MUST recover valid local artwork for existing owners before audio outcome/early return, without creating catalog entities, changing audio state, clearing reviews, granting cleanup or writing an audio receipt. | V03 |
| ADR-0100-C04 | Primary/additional replacement MUST recheck expected identity, owner lock, cancellation and current revision inside the owner-lock transaction. | V04 |
| ADR-0100-C05 | Provider calls MUST occur only in the worker, require explicit configuration, use verified typed identity, honor budgets and stop after the first qualified publication. | V05 |
| ADR-0100-C06 | Local image bytes and derivatives MUST remain on Storage Volumes; PostgreSQL stores only scalar metadata and safe provenance. | V06 |
| ADR-0100-C07 | Bulk all-missing selection MUST be server-resolved over the full discography and MUST ignore page/filter state; existing primaries are never replaced by that operation. | V07 |
| ADR-0100-C08 | Nightly work MUST be bounded, resumable, idempotent per local date and pauseable; preview MUST make no provider calls or artwork changes. | V08 |
| ADR-0100-C09 | API additions MUST remain additive under `/api/v1`, require existing catalog authorization, retain CSRF/origin checks and redact credentials and raw provider responses. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Rejected audio can still improve an existing catalog's artwork.
- Manual wins, locks, cancellation and stale requests are enforced at one
  transaction boundary.
- Operators can see durable progress, provenance, failures and prior revisions.
- Default deployment remains fully local and makes no provider requests.

### Negative consequences and risks

- The schema and job surface grow (purpose, provenance, targets, exclusions,
  locks, cache/budgets, schedule).
- Provider contracts and permitted-use terms change; each adapter needs
  revalidation and credentials remain operator-managed.
- Conservative classification may retain some images as additional/unknown
  rather than using them as a primary. This is preferable to a wrong match.
- Visual equivalence and very large-catalog qualification require dedicated
  evidence and may remain partial after initial implementation.

### Compatibility and product behavior

All operations are additive under `/api/v1`; existing upload/fetch/delivery
remain. Existing rows are backfilled to a reasonable purpose by owner kind.
The artwork inventory gains additive purpose metadata. Changelogs record the
behavioral additions under Unreleased.

## 8. Security, privacy and data integrity

Provider credentials are typed secrets that never render in Debug or API
configuration output. Candidate/provider payloads are untrusted; adapters use
the shared bounded transport, public-address checks, pinned resolution,
credential-free URLs and explicit host-restricted redirects. Only necessary
typed identity and provider ids are persisted. No filesystem path from a client
is accepted. Operator actions retain the account/session, capability, CSRF,
same-origin and recent-auth rules. Publication uses the owner lock and expected
revision; failed or cancelled requests retain the current image.

## 9. Performance, memory and operational implications

Local scans are bounded by depth/candidate count and run off the async task for
decode/derivative work. Provider work uses bounded candidate counts, per-provider
daily counters and worker concurrency. Nightly enumeration uses indexed keyset
pages and per-kind cursors. Target/page queries are indexed. A 50k Artist /
100k Release benchmark, provider live qualification and soak behavior are
qualification work, not implied by unit/fixture tests.

## 10. Implementation, migration and recovery

Migrations 0110–0118 add purpose/provenance/target/batch/cache/exclusion/lock/
release identifier tables, proposed identity evidence, provider throttling and
credential blocks, lookup serialization, the active-nightly guard and durable
per-provider target attempt history, and register the `artwork_search` job
kind/control/schedule kind. Local recovery is called from the real ingest handler before audio
processing. The manager and provider modules are wired to the worker,
scheduler, admin API and Admin UI. Existing manual artwork paths remain the
same entry points. Rollback is disabling provider modes and pausing/deleting the
schedule; the additive schema remains forward-only and compatible.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0100-C01 | Classifier unit tests; purpose/role assertions in manager tests | Logo/back/technical images cannot fill a front/portrait | Passed in focused unit/integration checks |
| V02 | ADR-0100-C02 | `artwork_classification` unit tests and corrupt/technical fixtures | No filename-only ownership; technical images excluded | Passed focused tests |
| V03 | ADR-0100-C03 | ART-09 handler integration with corrupt audio and rejected source descriptions | Two primaries plus logo/booklet recovered; zero Tracks; no receipt; retry idempotent; rejection remains a failure | Passed `artwork_manager` corrupt-audio and malformed-source fallback tests |
| V04 | ADR-0100-C04 | Conditional publication and lock/cancel tests | Manual upload wins; stale/locked/cancelled writes do not publish | Passed focused integration test |
| V05 | ADR-0100-C05 | Controlled CAA fixture, provider-budget/redirect/rate-limit unit tests and source-MBID ingestion | Qualified front publishes with provenance; disabled provider makes no call; failures and budgets classify safely; source evidence is proposed only | Fixture, budget/failure and source-MBID end-to-end tests passed |
| V06 | ADR-0100-C06 | Migration/schema review and stored derivative assertions | No binary columns; bytes on Volume; derivatives referenced | Database-rule gate and integration assertions |
| V07 | ADR-0100-C07 | Server-side Artist summary/filter and bulk UI/API tests; 61-Release browser scenario | Whole discography counted; selected/all-missing scopes correct | API coverage and 61-Release pagination/filter E2E passed |
| V08 | ADR-0100-C08 | Schedule seed/tick tests and nightly handler tests | Idempotent once per local date; future-seeded schedule; pause respected; runtime-capped admission resumes | Schedule regressions and bounded nightly admission/runtime tests passed; DST benchmark pending |
| V09 | ADR-0100-C09 | Contract route inventory, capability/scope and API tests | Additive routes covered; unauthorized calls denied | Contract, capability and security gates passed; manual E2E 45 passed, 7 skipped |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Adds purpose, safe replacement and provenance while preserving additional-artwork roles |
| Refines | [ADR-0066](0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md) | Numbered band photographs remain artist imagery; local recovery runs before audio effects and respects purpose |
| Related | [ADR-0065](0065-automatic-cover-detection-release-root.md) | Existing bounded cover-root evidence remains the source of release-root covers |
| Refines | [ADR-0096](0096-public-https-artwork-image-fetch.md) | Manual URL fetch remains no-redirect; provider adapters use a separate explicitly bounded redirect policy |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects in PostgreSQL |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive `/api/v1` MINOR contract changes |
| Requirement | [Melodee-Artwork-PRD.md](../../design/artwork-manager/Melodee-Artwork-PRD.md) | Product requirements including ART-09 |
| Requirement | [Melodee-Inbound-Artwork-Addendum.md](../../design/artwork-manager/Melodee-Inbound-Artwork-Addendum.md) | Inbound local recovery specifics |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-20 | Accepted and implementation authorized | Project owner | Direct instruction to fully implement the Artwork Manager from the five design inputs in this session |

## 14. As-built reconstruction and outstanding decisions

This is a decision record, not an as-built reconstruction. Implementation and
focused automated verification have progressed under the owner instruction,
including the 140-case classification harness, 14 of 15 directory scenarios, the
61-Release browser scenario, a 50k/100k benchmark and the manual Admin UI E2E
suite, source-provided MusicBrainz evidence and malformed-source ART-09
fallback. All 16 audio-outcome artwork scenarios now have executable coverage.
Remaining work is tracked in `design/artwork-manager/WORKLOG.md`: final
independent audit and live-provider qualification where an operator supplies
approved credentials. No further
architectural decision is requested to proceed with these verification steps.
