---
id: ADR-0067
title: "Drop janitor with signature-bound processing receipts"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - background-processing
  - storage
summary: "Automatic ingestion writes a hidden, signature-bound processing receipt into each directory it fully processes; a bounded drop-janitor job reclaims processed residue, empty directories and sidecars through the existing guarded consumption mechanism, with a layered fail-closed safety model, a report-only rollout phase and catalog-digest cross-checks, so the inbound drop stops accumulating directories the operator must delete by hand."
date_recorded: "2026-12-11"
date_proposed: "2026-12-11"
date_accepted: "2026-12-11"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner direct instruction \"approved\" in the 2026-12-11 session, following presentation of the ADR-0067 decision summary (janitor workflow, signature-bound receipts, layered fail-closed safety model, report-only rollout) and the .melodee-processed.json receipt-naming choice; the record was accepted as drafted."
status_authority: "Project owner"
status_reference: "Same acceptance event as decision_reference: owner instruction \"approved\", 2026-12-11 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0004
  - ADR-0009
  - ADR-0047
  - ADR-0050
  - ADR-0051
  - ADR-0054
  - ADR-0055
  - ADR-0060
  - ADR-0064
  - ADR-0066
legacy_ids: []
qualification: "Accepted by the project owner 2026-12-11. Implementation and automated verification (sections 10 and 11) were completed on 2026-12-11 with synthetic/disposable resources; production qualification and the first enforce run remain outstanding. The janitor's harvest step builds on the ADR-0066 watcher attachment path and the ADR-0054 role model (see section 14), and its scan reuse assumes the ADR-0055 fair-truncation behavior shipped in API 1.4.8. Enforce-mode deletion remains gated behind owner review of the dry-run report (section 4.5)."
---

# ADR 0067 — Drop janitor with signature-bound processing receipts

## 1. Context and problem statement

The automatic-ingest watcher ([ADR-0004](0004-automatic-ingest.md)) consumes a
watched directory only after its ingest job commits one Track per discovered
audio file, and [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md)
extends that cleanup to media-free release ancestors. Both paths are
**event-driven**: cleanup fires only when a candidate is consumed during a
scan. The 2026-12-11 production review of the inbound drop
(`/mnt/fileserver_incoming/complete`, 58 top-level entries, ~17.5 GB) showed
what that leaves behind:

- **19 audio+image directories (~8.2 GB)** whose releases were ingested
  *before* the 2026-12-11 cleanup deploy. The watcher scan skips stable-handled
  directories ([ADR-0055](0055-fair-bounded-auto-ingest-scans.md)), so nothing
  ever revisits them; their artwork and sidecar residue stays forever.
- **37 image-only directories (~9.5 GB)** with no audio at all — discography
  roots whose album subdirectories were consumed while the root kept orphaned
  imagery (`logo.jpg`, numbered scans `01.jpg`–`06.jpg`, `Back.jpg`), plus
  artwork-only "compilations" whose audio never arrived. A directory with no
  audio is never a candidate ([ADR-0004](0004-automatic-ingest.md) C04), so no
  ingest job, no consumption and no cleanup ever reaches it.
- **Held-incomplete directories** (downloader provenance JSON, partial audio,
  `source.incomplete`) that are correctly deferred but have no re-drop
  workflow or alert, so they strand silently.
- **Non-media content** (a 9 GB / 148-PDF magazine collection, a downloader
  `.resume` artifact) with no handling path at all.

The recognized cover names (`cover`, `front`, `albumart`, `album`, `art`,
`folder`) and artist-image conventions ([ADR-0066](0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md))
attach **only during an ingest job**; anything ingested before those paths
shipped, or sitting in a directory that never becomes a candidate, keeps its
images unreferenced. The owner's directive on 2026-12-11: *"Melodee needs a
better way to clean up and delete directories that it processed already. I
don't want to keep manually discovering contents and deleting directories
point forward."* The owner proposed the core mechanism — ingestion drops a flag
file (e.g. `.processed.melodee`) listing what was processed, and a janitor
reads that flag as the signal that cleanup is safe — and raised the governing
constraint: *"trying to avoid race conditions."*

Affected boundaries: the auto-ingest watcher and ingest pipeline (api), the
inbound drop tree (infrastructure, [ADR-0047](0047-inbound-sibling-of-volume.md)),
and operator visibility of drop health. Without a decision, the drop keeps
accumulating processed residue and image-only directories that only manual
filesystem archaeology can explain and remove.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Stop manual discovery/deletion of processed drop directories | Owner instruction 2026-12-11 | A bounded janitor reclaims processed residue automatically |
| Delete only what was processed or unambiguous processing residue; never by extension alone | Owner instruction 2026-12-11; safety hardening | The processing ledger/receipt authorizes deletion; file-type lists classify residue |
| Empty directories are always deleted | Owner instruction 2026-12-11 | Empty-dir rule with drop-root, marker and quiescence guards |
| Sidecars (`nfo`, `sfv`, `m3u`, and peers) are deleted after processing | Owner instruction 2026-12-11 | Sidecar policy scoped to ingested/flagged directories only |
| A flag means "done with *that version* of the directory", not "delete unconditionally" | Owner race-condition concern 2026-12-11 | Receipts are signature-bound and invalidated on any change |
| No new service, broker or runtime component | Root `AGENTS.md`; [ADR-0004](0004-automatic-ingest.md) alternatives | The janitor is a job kind on the existing scheduler reusing watcher machinery |
| No OpenAPI contract change for auto-ingest control | [ADR-0004](0004-automatic-ingest.md) C02; [ADR-0016](0016-ecosystem-versioning.md) | `JobSchedule.kind` is an open string in the contract; a new job kind is internal (verified against `api/openapi/v1/openapi.json`) |
| Never blanket-delete the drop; other inbound utilities create files there | Owner constraint recorded in [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | Bounded, fail-closed sweeps; unknown content is reported, never deleted |
| Video-only material is never deleted by the watcher | [ADR-0050](0050-inbound-video-handling.md) C01 | Media classification and deletion respect the video policy |
| Enqueue/consume only after observed quiescence | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | The janitor inherits the quiescence gate and signature primitive |
| All janitor work stays inside the resolved inbound root | [ADR-0047](0047-inbound-sibling-of-volume.md); [ADR-0004](0004-automatic-ingest.md) C03 | One shared inbound-root resolution; symlink refusal |
| Deletion is guarded, never partial, and recoverable | [ADR-0004](0004-automatic-ingest.md) C05; [ADR-0009](0009-storage-and-ingestion.md) | Reuse the rename-into-`.consumed`-then-delete consumption mechanism |
| Eligible artist imagery is preserved before a residue directory is deleted | [ADR-0066](0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md) | Harvest step reuses the watcher attachment path before deletion |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep current behaviour; operator deletes residue by hand | No new code | The owner explicitly rejects ongoing manual discovery/deletion; the drop grows without bound | Rejected |
| Delete by file-type allowlist alone (e.g. remove every `.jpg`, `.nfo`) | Simple; matches the owner's first framing | Extension is not proof of processing: a `.jpg` in a pending directory may be an un-ingested band photograph, a `.cue` in an incomplete rip is still needed context; risks silent data loss | Rejected as the *authorization* mechanism; retained as the *classifier* of residue |
| Periodic sweep that deletes every media-free directory in the drop | Also clears first-sighting residue and image-only dirs | Blanket deletion of other utilities' directories and of video-only material; violates the no-blanket-delete constraint and [ADR-0050](0050-inbound-video-handling.md) C01 | Rejected |
| Ledger-only janitor (no in-directory receipts) | No new filesystem writes | No self-describing, human-auditable signal; every sweep must re-derive processing state from the database; operators cannot see why a directory still exists | Not recommended; superseded by receipts |
| In-directory receipt as the *sole* deletion authority | Minimal per-sweep work | A stale or forged receipt would authorize deletion of new or un-ingested content; no defense if catalog entries were removed | Rejected as sole authority; receipts authorize, the catalog cross-check confirms |
| Dedicated janitor daemon/service | Independent lifecycle | New runtime component, operational surface and failure modes; forbidden by the monorepo boundary rules | Rejected |
| New `drop_janitor` job kind on the existing scheduler, with signature-bound receipts, a layered fail-closed safety model and a ledger fallback for flagless directories | Bounded, auditable, reuses watcher machinery and the guarded consumption path; receipts give provenance and human visibility; ledger fallback covers pre-deploy residue | New job kind and handler; deletion surface grows; requires the report-only phase to build operator trust | **Recommended** |
| Janitor as a bounded phase inside the existing `auto_ingest` scan | Zero new job kinds; reuses the scan claim directly | Couples janitor cadence to scan cadence and overloads the scan handler; no independent pause/audit; no advantage on contract (both keep `JobSchedule.kind` an open string) | Not recommended; the separate kind is operationally cleaner |

## 4. Decision

Authorized by the project owner on 2026-12-11 (section 13). The decision has
five parts, plus explicit scope limits in 4.6.

### 4.1 Processing receipts

When automatic ingestion **fully processes** a watched directory (the existing
commit gate of [ADR-0004](0004-automatic-ingest.md) C04), the ingest path
writes a hidden **processing receipt** `.melodee-processed.json` into that
directory before attempting consumption. The receipt records:

- a schema version;
- the directory's **content signature** at processing time (the
  [ADR-0051](0051-auto-ingest-quiescence-gate.md) C02 signature — sorted
  `name/size/mtime` facts of regular, non-hidden files);
- the ingest **job id** that processed it;
- a per-file list: relative path, content digest, and disposition
  (`track:<id>`, `release-artwork:<role>`, `artist-artwork:<role>`,
  `reused`, `sidecar`, `skipped:<reason>`);
- a timestamp and the Melodee version.

The receipt name is hidden (dot-prefixed), so it is **invisible to signature
computation** (verified: `auto_ingest_signature` skips names beginning with
`.`) and cannot destabilize the scan or quiescence state. Receipt writing is
best-effort: a failure never fails ingestion, and the janitor falls back to
ledger analysis. When consumption succeeds, the receipt leaves with the
directory; the receipt only persists for directories that survive processing
(deferred consumption, partial consumption, shared directories, end-of-release
additions) — exactly the janitor's work set. The durable audit record remains
the database; the receipt is a janitor signal and an operator-visible
provenance artifact, not the audit of record.

### 4.2 The drop janitor

A new internal job kind `drop_janitor` runs on the existing scheduler (one
schedule per active volume, seeded like `auto_ingest`, controlled through the
existing schedule endpoints — no contract change). Each run is bounded per
cycle (its own entry/directory budget, fair-truncation style after
[ADR-0055](0055-fair-bounded-auto-ingest-scans.md)), limited to one running
instance by `job_type_control`, and audits every action as `ingest.janitor`.
For each directory in the resolved inbound drop tree it classifies and acts:

1. **Receipt present, signature matches, catalog cross-check resolves** — the
   directory was fully processed and nothing changed since. Harvest eligible
   artist imagery (section 4.4), then treat the remaining files as residue and
   reclaim the directory through the guarded consumption mechanism.
2. **Receipt present, signature differs** — new or changed content since
   processing. **Invalidate the receipt**; the directory is an ordinary
   candidate again and is never deleted on a stale receipt.
3. **Receipt present but unparseable, or a catalog digest no longer resolves**
   (e.g. the release was hard-deleted per
   [ADR-0048](0048-administrative-catalog-deletion.md)) — fail closed: do not
   delete; report.
4. **No receipt, directory is stable-handled and ledger-verified processed**
   (every media file's digest resolves in the catalog) — write a backfilled
   receipt, then reclaim as in case 1. This is the retroactive path that
   cleans residue processed before receipts existed, automating the one-time
   operator cleanup that [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md)
   section 14 deferred.
5. **Truly empty directory** (no files except a receipt, plus empty
   subdirectories) and quiescent — delete. The drop root, directories carrying
   storage-volume markers, and the hidden `.consumed` area are never deleted.
6. **Held-incomplete / in-flight** (downloader provenance, `source.incomplete`,
   a queued/running job references the directory) — never touch; report with
   age and reason so "re-drop these" becomes a visible list.
7. **Non-media that was never content** (e.g. PDF collections, documents,
   downloader `.resume` artifacts) — never auto-deleted; **report only** for
   owner disposition.

All deletions reuse the existing rename-into-`.consumed`-then-bounded-purge
mechanism ([ADR-0004](0004-automatic-ingest.md),
[ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md)); the
janitor introduces no second deletion path. Deletion is idempotent: a second
actor renaming the same directory receives "already gone" and treats it as a
no-op.

### 4.3 Policy categories

File-type lists **classify** residue; they never authorize deletion by
themselves (the receipt/ledger authorizes). Three categories, configurable:

- **Sidecars** — deleted only when the containing release is ingested or the
  directory is flagged residue: `nfo`, `sfv`, `m3u`, `cue`, `log`, downloader
  provenance JSON, `.resume`, and operator-extensible peers. Never deleted from
  a directory with pending or incomplete media.
- **Residue-of-processed** — everything left in a ledger-verified processed or
  flagged directory (orphaned artwork, unknown files), deleted with the
  directory.
- **Report-only** — non-media never ingested and held-incomplete content;
  flagged for the owner, never auto-deleted. This is the boundary that keeps a
  magazine collection or another utility's directory safe.

### 4.4 Harvest before delete

Before reclaiming a residue directory, the janitor runs the
[ADR-0066](0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md)
artist-artwork attachment over the directory's images (and the
[ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) role model for
gallery imports), so an eligible `artist.jpg` / numbered band photograph
becomes artist imagery instead of garbage. Logos and numbered scans that match
no convention are deleted as residue. Harvest is best-effort and bounded, and
never replaces owner-set artwork.

### 4.5 Phased rollout

1. **Report-only** — the janitor classifies and reports (audit + CLI
   `melodee admin drop-janitor --dry-run` + an Admin UI drop-health view); it
   deletes nothing. Operators see exactly what it *would* do.
2. **Enforce** — ledger-verified deletions (empty directories, sidecars of
   processed releases, processed-residue and flagged directories). The
   dry-run report is a prerequisite; every deletion is audited.
3. **Policy and harvest** — configurable sidecar/residue lists, artwork
   harvest, re-drop reporting.

The first enforce run, after the backfill of case 4, reclaims the current
production residue.

### 4.6 What is unchanged and out of scope

Unchanged: the post-consume ancestor cleanup of
[ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) (the
janitor adds a second, periodic path; it does not replace the immediate
one), the quiescence gate ([ADR-0051](0051-auto-ingest-quiescence-gate.md)),
the video policy ([ADR-0050](0050-inbound-video-handling.md)), manual
ingestion, the consumption mechanism, and the OpenAPI contract. Out of scope:
deleting non-media that was never content (reported only), deleting outside the
resolved inbound root, replacing owner-set artwork, deleting from directories
with pending jobs, and any second deletion path. Re-dropping complete audio for
held-incomplete releases remains the operator's action; the janitor only makes
those directories visible.

## 5. Rationale

The owner's receipt idea is the right core: it makes the "Melodee is done with
this directory" signal **durable, self-contained and human-auditable**, and it
decouples processing from cleanup. The single hardening that makes it safe is
**signature-binding** — the receipt records the directory signature at
processing time, so a stale receipt can never authorize deletion of new
content. That closes the one race the flag mechanism genuinely introduces.

Deletion authority is kept with the **processing ledger**, not the file-type
list: extensions classify residue, but only a receipt (confirmed by a catalog
digest cross-check) or ledger verification authorizes deletion. This is what
protects a band photograph in a pending directory, a cue sheet in an incomplete
rip, and a magazine collection that is not music at all.

The layered safety model reuses primitives that already ship and are tested —
the quiescence gate, the rename-into-`.consumed` handoff, `job_type_control`
claims, idempotent deletion, and the hidden-file signature convention — rather
than inventing new concurrency machinery, so the genuinely new race surface is
small (stale receipts, catalog drift) and each is closed by one comparison or
one bounded query. The report-only phase builds operator trust before any
deletion is enabled, and the ledger fallback (case 4) means the design covers
the *existing* mess, not just future drops.

## 6. Binding architectural constraints and invariants

Binding on acceptance (Accepted 2026-12-11). Constraint IDs use ADR-0067.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0067-C01 | After automatic ingestion fully processes a watched directory, the ingest path MUST write a hidden `.melodee-processed.json` receipt recording the directory's content signature, the job id, a per-file digest+disposition list, a timestamp and the Melodee version; receipt write failure MUST NOT fail ingestion. | V01 |
| ADR-0067-C02 | The receipt MUST be a hidden (dot-prefixed) file and MUST NOT alter the content signature or quiescence state of its directory. | V02 |
| ADR-0067-C03 | The janitor MUST reclaim a flagged directory only when the receipt's recorded signature equals the directory's current signature; a mismatch MUST invalidate the receipt and leave the directory as an ordinary candidate. | V03 |
| ADR-0067-C04 | Before any janitor deletion, every content digest the deletion would destroy MUST resolve to a committed catalog asset or artwork; a digest that does not resolve MUST block deletion and be reported. | V04 |
| ADR-0067-C05 | The janitor MUST NOT delete a directory that holds unprocessed audio or video, is referenced by a queued/running ingest job, carries downloader provenance or `source.incomplete`, or is not quiescent. | V05 |
| ADR-0067-C06 | All janitor deletions MUST reuse the rename-into-`.consumed`-then-bounded-purge mechanism, MUST be confined to the resolved inbound root with symlink refusal, MUST NOT delete the drop root or storage-volume marker directories, and MUST be idempotent. | V06 |
| ADR-0067-C07 | Non-media that was never ingested (e.g. PDFs, documents, downloader resume artifacts) and held-incomplete content MUST be report-only and MUST NOT be auto-deleted. | V07 |
| ADR-0067-C08 | Sidecar files MUST be deleted only when the containing release is ingested or the directory is flagged/verified residue; never from a directory with pending or incomplete media. | V08 |
| ADR-0067-C09 | Before reclaiming a residue directory, the janitor MUST run the ADR-0066 artist-artwork harvest (best-effort, bounded, never replacing owner-set artwork) over the directory's eligible imagery. | V09 |
| ADR-0067-C10 | The janitor MUST be bounded per cycle, limited to one running instance, and MUST audit every reclaim, invalidation, backfill and report-only classification as `ingest.janitor`; a corrupt or unparseable receipt MUST fail closed to report-only. | V10 |
| ADR-0067-C11 | The janitor MUST NOT change the OpenAPI contract, the post-consume ancestor cleanup of ADR-0064, the quiescence gate of ADR-0051, the video policy of ADR-0050, or manual ingestion. | V11 |
| ADR-0067-C12 | Enforce-mode deletion MUST be gated behind a dry-run report; the report-only phase MUST delete nothing. | V12 |

## 7. Consequences and trade-offs

### Positive consequences

- The drop stops accumulating processed residue, image-only discography roots
  and consumed-release leftovers; the operator no longer performs filesystem
  archaeology to explain or remove them.
- Every surviving directory carries a human-readable receipt explaining what
  Melodee took and why the directory is still there; drop health becomes
  observable instead of discovered.
- The design reclaims the *existing* production mess (case 4 backfill),
  automating the one-time cleanup ADR-0064 deferred, and preserves eligible
  artist imagery via harvest instead of deleting it.
- Held-incomplete directories become a visible re-drop list with age and
  reason, instead of silent stranding.

### Negative consequences and risks

- The deletion surface grows beyond candidate consumption to a periodic sweep.
  Mitigations: the layered fail-closed model (C03–C07), the guarded consumption
  mechanism (C06), the report-only phase (C12), and the catalog cross-check
  (C04). Consciously accepted risk: a bug in classification could delete
  content the owner still wants; the dry-run phase and per-action audit are the
  mitigations, and the owner remains the authority for enforce-mode enablement.
- Receipts add one small file write per fully-processed directory and one
  hidden file to surviving directories. Bounded and inert; a receipt is
  deleted with its directory on successful consumption.
- The janitor depends on the ledger and catalog digests; a database or storage
  inconsistency degrades the janitor to report-only (fail closed), it does not
  cause incorrect deletion.
- Backfilling receipts for pre-deploy residue requires one digest-resolution
  pass per surviving directory; bounded per cycle.

### Compatibility and product behavior

- **No OpenAPI contract change**: `JobSchedule.kind` is an open string and the
  new `drop_janitor` kind is internal (verified against
  `api/openapi/v1/openapi.json`); auto-ingest control keeps using the existing
  schedule endpoints per ADR-0004-C02. If any consumer-visible surface is added
  later (Admin UI drop-health view, CLI command), it follows ADR-0016
  compatibility rules with re-vendoring and regenerated bindings.
- No schema migration is required for the receipt (filesystem artifact) or the
  janitor (reuses `auto_ingest_album_state` and the job tables); if a later
  phase persists janitor state, that is a separate additive migration.
- Authorized behavior change (on acceptance): the inbound drop is reclaimed
  automatically beyond the ADR-0064 event-driven cleanup. This extends, and
  does not weaken, existing cleanup guarantees.
- Unattended appliance behavior extends; manual ingestion and already-published
  catalog media are unaffected.

## 8. Security, privacy and data integrity

The janitor introduces no new trust boundary, authentication surface or secret.
All paths resolve through the single inbound-root resolution
([ADR-0047](0047-inbound-sibling-of-volume.md)) with symlink refusal and
traversal rejection, so library trees can never be scanned or mutated
([ADR-0004](0004-automatic-ingest.md) C03). Deletion is authorized only by a
processing receipt confirmed by a catalog digest cross-check, or by ledger
verification; any ambiguity (corrupt receipt, unresolved digest, unknown state,
unreadable subtree) fails closed to report-only. The catalog cross-check also
protects integrity against catalog drift: content whose catalog entries were
removed (e.g. hard deletion per
[ADR-0048](0048-administrative-catalog-deletion.md)) is reported, not deleted.
Owner-set artwork is never replaced by the harvest step. Filesystem failures
leave directories untouched and report an actionable reason, preserving the
source-custody recovery model of [ADR-0009](0009-storage-and-ingestion.md).

## 9. Performance, memory and operational implications

Each janitor run is bounded by its own per-cycle directory/entry budget with
fair truncation after [ADR-0055](0055-fair-bounded-auto-ingest-scans.md), runs
at most one instance at a time under `job_type_control`, and reuses the
watcher's existing signature computation (no file-content reads for
classification). The catalog digest cross-check is one bounded query per
candidate directory; harvest and gallery imports are bounded per run. Cost is
negligible against ingest work. Observability: the `ingest.janitor` audit entry
records per-run counts (reclaimed, invalidated, backfilled, sidecars-deleted,
empty-deleted, reported, deferred, first failure reason), and the report-only
phase produces a dry-run report operators can review before enforce mode. Known
limit: a drop larger than one cycle's budget drains across successive cycles
(cycle time = directories / budget × interval), which is acceptable at this
product's scale.

## 10. Implementation, migration and recovery

Implementation lives in the API watcher/ingest path
(`api/src/job_handlers.rs` for the janitor job kind, classification and
reclaim; the ingest completion path for receipt writing; reuse of
`auto_ingest_signature`, the `.consumed` move-and-purge, and the ADR-0066
attachment helpers). The new `drop_janitor` schedule is seeded per active
volume like `auto_ingest`. There is **no database migration** for the receipt
or the janitor; if a later phase persists janitor state, it is a separate
additive migration following the repository migration policy. Rollout follows
section 4.5 (report-only → enforce → policy/harvest); enforce mode is enabled
by the owner after reviewing the dry-run report. Recovery: an interrupted
janitor run leaves moved trees in `.consumed`, where the existing bounded purge
retries them; a receipt is inert until a janitor run reads it, so rolling back
the feature only stops future sweeps (existing receipts and residue are
harmless); the backfill pass is idempotent and can be re-run. The detailed
implementation plan, config surface and consumer surfaces (Admin UI
drop-health, CLI command) are follow-up work, not part of this record.

## 11. Verification and architectural fitness

Implementation and automated verification were completed on 2026-12-11. All
tests are synthetic/disposable: `api/tests/drop_janitor.rs`,
`api/tests/auto_ingest.rs`, and the unit tests in
`api/src/ingest/receipt.rs`, `api/src/ingest/janitor.rs` and
`api/src/job_handlers.rs`. Production qualification (real inbound volume and the
owner-gated first enforce run) remains outstanding; see section 14.

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0067-C01 | `drop_janitor::automatic_ingest_writes_a_hidden_signature_bound_receipt` (disposable DB + real ingest); `drop_janitor::receipt_write_failure_does_not_fail_ingestion` (read-only source) | Receipt written with schema/signature/job id/digests/dispositions; ingest succeeds when the write fails | Passed 2026-12-11 |
| V02 | ADR-0067-C02 | `job_handlers::tests::processing_receipt_is_invisible_to_content_signatures`; `ingest::receipt` unit tests | Direct and subtree signatures (and quiescence state) identical before/after receipt write and invalidation | Passed 2026-12-11 |
| V03 | ADR-0067-C03 | `drop_janitor::report_only_classifies_and_deletes_nothing` (stale receipt); `drop_janitor::enforce_reclaims_only_verified_directories` | Stale receipt invalidated, directory re-candidated, never deleted | Passed 2026-12-11 |
| V04 | ADR-0067-C04 | `drop_janitor::enforce_reclaims_only_verified_directories` (unresolved digest after hard deletion) | Deletion blocked and reported | Passed 2026-12-11 |
| V05 | ADR-0067-C05 | `drop_janitor::pending_video_provenance_report_only_and_queued_are_never_touched`; first-run non-quiescent deferral in `report_only_classifies_and_deletes_nothing` | Pending audio, video-only, provenance/incomplete, queued-job and non-quiescent directories untouched | Passed 2026-12-11 |
| V06 | ADR-0067-C06 | `drop_janitor::enforce_reclaims_only_verified_directories` (`.consumed`, marker/root protection, idempotent repeat); `job_handlers::tests::consumed_move_is_guarded_and_reports_already_gone`; existing symlinked-`.consumed` guard test | Guarded move-and-purge, confined, idempotent; no second deletion path | Passed 2026-12-11 |
| V07 | ADR-0067-C07 | `drop_janitor::pending_video_provenance_report_only_and_queued_are_never_touched` (PDF and `.resume`) | Report-only; never auto-deleted | Passed 2026-12-11 |
| V08 | ADR-0067-C08 | `drop_janitor::enforce_reclaims_only_verified_directories` (sidecar with processed release); `pending_video...` (sidecar with pending audio) | Sidecars deleted only with a verified processed directory; kept with pending media | Passed 2026-12-11 |
| V09 | ADR-0067-C09 | `drop_janitor::harvest_attaches_artist_artwork_before_reclaim` (synthetic 400×400 `Band 01.jpg`, then a second residue directory after the artist has primary artwork) | Artist artwork harvested before reclaim; the owner-populated primary artwork is never replaced | Passed 2026-12-11 |
| V10 | ADR-0067-C10 | `drop_janitor::per_cycle_budget_is_fair_and_audited`; `report_only_classifies_and_deletes_nothing` (corrupt receipt fail-closed); `auto_ingest::drop_janitors_are_seeded_once_per_active_volume_and_never_recreated`; migration 0099 control row (`max_running = 1`) | Bounded, single-instance, audited as `ingest.janitor`, fail-closed | Passed 2026-12-11 |
| V11 | ADR-0067-C11 | `make contracts-check` / `python3 scripts/contracts.py check`; no OpenAPI change; existing ADR-0064/0051/0050 suites in the API gate | No contract or governed-behavior change | Passed 2026-12-11 |
| V12 | ADR-0067-C12 | `drop_janitor::report_only_classifies_and_deletes_nothing` (two report-only runs; every directory retained; dry-run report persisted) | No deletion before enforce | Passed 2026-12-11 |

Case-4 backfill is additionally covered by
`drop_janitor::ledger_verified_directory_is_backfilled_then_reclaimed`: the dry
run names the backfill candidate, enforce writes the retroactive receipt, audits
`ingest.janitor.backfill`, and reclaims through the guarded mechanism.

Test gaps: none in the automated scope above. Environmental blockers: production
qualification requires the real inbound volume and owner enablement of enforce
mode; neither is exercised automatically and neither is claimed here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0004](0004-automatic-ingest.md) | Watcher discovery, candidate granularity, consumption and the no-contract-change control plane the janitor extends |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Source custody and recoverable, bounded filesystem work |
| Related | [ADR-0047](0047-inbound-sibling-of-volume.md) | The single inbound-root resolution and symlink/containment rules the janitor inherits |
| Related | [ADR-0050](0050-inbound-video-handling.md) | Video-only skip and video-deletion policy; C01 shapes the janitor's media classification |
| Related | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | The quiescence gate and the hidden-file content-signature primitive the receipt and janitor reuse |
| Related | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | The artwork role model and gallery dedup the harvest step uses; that record is Accepted (2026-12-12) (see section 14) |
| Related | [ADR-0055](0055-fair-bounded-auto-ingest-scans.md) | Fair-truncation bounding the janitor's per-cycle budget mirrors; that record is Accepted (2026-12-12) (see section 14) |
| Related | [ADR-0060](0060-source-digest-exact-byte-reuse.md) | Content-digest lookup against committed assets, reused by the catalog cross-check |
| Related | [ADR-0064](0064-auto-ingest-cleans-up-ingested-release-directories.md) | The event-driven post-consume cleanup the janitor complements; its section 14 one-time operator cleanup is automated by the case-4 backfill |
| Related | [ADR-0066](0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md) | The watcher artist-artwork attachment path the harvest step reuses |
| Requirement | Owner instruction 2026-12-11 | Janitor requirement, receipt mechanism proposal and race-condition constraint |

## 13. Decision authority and lifecycle history

This record was authored as `Proposed` by a coding agent on owner instruction
and **Accepted by the project owner on 2026-12-11**. The owner directed the
janitor, proposed the processing-receipt flag mechanism, and raised the
race-condition constraint, then approved the record as drafted — including the
`.melodee-processed.json` receipt naming — following presentation of the
decision summary. It is now binding architectural authority; implementation may
proceed subject to the phased rollout (section 4.5), with enforce-mode deletion
gated behind owner review of the dry-run report. Acceptance, rejection or
amendment of the decision remains reserved to the project owner.

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-11 | Proposed | Coding agent on owner instruction | Owner instruction in the 2026-12-11 session: "Melodee needs a better way to clean up and delete directories that it processed already. I dont want to keep manually discovering contents and deleting directories point forward."; owner proposed the `.processed.melodee` processing-receipt flag mechanism and the race-avoidance constraint; the agent hardened the design (signature binding, layered safety model, ledger fallback, report-only rollout) and authored this record for owner review. |
| 2026-12-11 | Accepted | Project owner | Owner direct instruction "approved" in the 2026-12-11 session, following presentation of the ADR-0067 decision summary (janitor workflow, signature-bound receipts, layered fail-closed safety model, report-only rollout) and the receipt-naming choice; the record was accepted as drafted. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a prospective proposal. Outstanding
items:

1. **Enforce-mode enablement** remains the owner's decision after reviewing the
   dry-run report (section 4.5 phase 2); the record itself was accepted on
   2026-12-11 (section 13). Implementation of the report-only phase may proceed.
2. **Dependency on Proposed records.** The harvest step builds on the ADR-0066
   watcher attachment path and the ADR-0054 role model; ADR-0054 itself remains
   `Proposed` (ADR-0066 activated its attachment path for watcher jobs without
   accepting it). The janitor's per-cycle bounding mirrors ADR-0055, which
   is `Accepted` (2026-12-12) though shipped in API 1.4.8. Owner acceptance of ADR-0054
   and ADR-0055 are separate decisions; this record does not imply or grant
   them.
3. **Consumer surfaces.** The Admin UI drop-health view and the CLI
   `melodee admin drop-janitor` command are follow-up consumer surfaces; if
   they become contract-visible, they follow ADR-0016 with re-vendoring and
   regenerated bindings. They are not part of this record's binding
   constraints.
4. **Production qualification.** Real-corpus qualification against the live
   inbound volume and the first enforce run (including the case-4 backfill of
   the current residue) remain separate operational work after implementation.