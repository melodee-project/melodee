# C# → Rust Feature Parity Plan

**Purpose.** Close the functional feature-parity gaps between the legacy C# Melodee
application (authoritative baseline) and the Rust/React rewrite, in phases ordered
by product impact. This is an implementation plan for coding agents; it specifies
*what outcome* each phase must produce and *how it will be verified*, not the
internal code. Agents choose the concrete implementation within the repository's
existing architecture and conventions.

**Source of truth for gaps.** Every gap in this plan is drawn from
`design/FEATURE-PARITY-MATRIX.csv` and the gap register (`GAP-REGISTER.csv`
artifact of the parity review). Gap IDs used here match those artifacts.
Baseline feature IDs (`NET-*`) refer to the C# capability inventory.

**Baseline / candidate revisions this plan closes toward:**
- C# baseline: `sph.2026-07-11.01` @ `4028b58d` (Melodee 2.2.0-era).
- Rust candidate: `work/audit-remediation-102` @ `4e0ecf3` (API 1.1.0).

**Governing repository rules** (from `AGENTS.md`) that constrain every phase:
- The API is authoritative. `api/openapi/v1/openapi.json` is the only contract
  artifact; consumers keep byte-identical vendored copies. Any wire change runs
  `make contracts` / `make contracts-check`; generated bindings are regenerated,
  never hand-edited.
- No binary objects in the database; media lives behind the storage boundary.
- Track, not Song, in domain-facing terminology.
- Never suppress warnings/tests/skips to pass a gate. `make check` is the local
  gate; a passing unit test is not runtime or release qualification.
- No secrets committed; disposable resources have unique namespace.

---

## 0. Phase map (status at a glance)

Status legend: **Planned** = scoped, not started · **In progress** · **Blocked**
(dependency or owner decision) · **Done** (all acceptance + gates green) ·
**Deferred** (owner-approved out of scope).

| # | Phase | Priority focus | Replacement blocker | Gaps | Status |
|---|-------|----------------|---------------------|------|--------|
| 1 | Automatic Ingestion & Library Topology | P0 | **Yes** | 4 | Planned |
| 2 | Operator Configuration & Processing Policy | P1 (foundation) | **Yes** | 9 | Planned |
| 3 | Metadata Enrichment & Artwork Providers | P1 | **Yes** | 3 | Planned |
| 4 | Playback, Transcoding & Client Compatibility | P1 | **Yes** (compat) | 8 | Planned |
| 5 | Listener State, Duplicates & Sharing Fidelity | P2 | No | 4 | Planned |
| 6 | Search, Discovery & Listening Surfaces | P2/P3 | No | 5 | Planned |
| 7 | Product Feature Areas (Requests, Charts, Podcasts, Radio, Jukebox, Party) | P2/P3 | No | 7 | Planned |
| 8 | Administration, Access Control, Onboarding & Extensibility | P2 | No | 4 | Planned |
| 9 | Diagnostics, Reporting, Config Portability, CLI & Long-tail | P2/P3 | No | 9 | Planned |
| — | **Total** | — | — | **53** | — |

**Ordering rationale.** Phase 1 removes the P0 "automatic ingestion" blocker that
defeats the product's core promise. Phase 2 is the configurability foundation many
later phases depend on (conversion, magic, imaging, stream limits, feature
switches, blacklist). Phase 3 (providers) and Phase 4 (playback/compat) are the
remaining P1 replacement blockers. Phases 5–9 close P2/P3 capability and
experience gaps in descending product impact. Phases may overlap in execution once
their prerequisites (stated per phase) are met, but a phase is not "Done" until its
exit criteria and `make check` pass.

**Cross-phase definition of done (applies to every phase):**
1. All listed gaps' acceptance criteria demonstrated (dev-stack or real-stack test).
2. Contract changes landed: `openapi.json` updated, `make contracts` run, every
   consumer regenerated (`make contracts-check` clean).
3. Migrations are forward-only, reviewed, and `melodee-api migrate --check` passes.
4. Unit + integration tests added and green in the component gate; real-stack
   scenario added where the phase touches an end-to-end workflow.
5. System documentation (`design/`, `api/docs/`, component `docs/`) updated.
6. User documentation updated where a user/operator-visible capability appears.
7. `CHANGELOG.md` and `design/STATUS.md` updated truthfully; no completion claim
   beyond what was actually verified.
8. No suppressed warnings, no skipped tests used to reach green.

---

## 1. Phase 1 — Automatic Ingestion & Library Topology

**Status:** Planned · **Priority:** P0 · **Replacement blocker:** Yes
**Objective:** Restore the "drop music → it appears" workflow with an automatic
discovery mechanism, a curated review→promotion path, and automatic self-healing
revalidation. This is the single most important phase.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-ING-001 | P0 | NET-ING-001, NET-ING-004, NET-ING-008, NET-LIB-005, NET-ADM-005 | Automatic inbound discovery self-enqueues ingest; no manual per-release step |
| GAP-ING-002 | P1 | NET-ING-002 | Curated staging/review→storage promotion (or documented single-stage model with review gate) |
| GAP-ING-003 | P2 | NET-ING-005 | Rejected-for-evidence items are revalidated automatically |
| GAP-LIB-001 | P2 | NET-LIB-001 | Typed library/root taxonomy sufficient for staging + inbound + aux roots |

### Prerequisites
- None blocking. Builds on the existing durable job runtime
  (`api/src/jobs_runtime.rs`), `store/operations.rs` schedules, and
  `ingest/pipeline.rs` / `JobKind::Ingest`.

### Implementation workstreams (agents implement)

**1.A Discovery mechanism (GAP-ING-001).**
- Add a discovery path that enumerates release directories under a volume's
  `inbound/` tree and enqueues one `Ingest` job per eligible release, without a
  caller-supplied `sourcePath`. Support both trigger styles and pick one as the
  reference: a periodic scheduled scan (registered/auto-seeded schedule, like the
  reviewed `cleanup` seed) and/or a bounded filesystem watch. Whatever is chosen
  must be idempotent and restart-safe.
- Introduce a durable discovery watermark so re-scanning does not duplicate work:
  record discovered release identity (path + generation) and stable dedupe keys
  per occurrence (reuse the `job_schedule_occurrence` style used by schedules).
- Readiness: do not enqueue a release whose files are still being written. Detect
  quiescence (e.g., stable mtime/size over a window, or an `.incomplete`/hidden
  convention) and only then enqueue.
- Enumerate multiple releases per scan within a bounded batch; cap per-tick work.
- Emit an operational report/audit row per discovery decision (enqueued, skipped,
  not-ready, duplicate) so the operator can see what happened.
- Admin UI: turn `/ingest/inbound` from "browse-and-enqueue-manually" into a
  discovery status view (pending/ready/processing/needs-review) while keeping a
  manual "scan now" and per-release "process" action.

**1.B Curated review → promotion (GAP-ING-002).**
- Provide a staging/review state for accepted-but-not-published content and an
  automatic promotion trigger (scheduled or chained), mirroring the C#
  Inbound→StagingAutoMove→LibraryInsert outcome. Minimum: items that need
  attention are held, resolvable in `/corrections/reviews`, and on approval are
  promoted to a storage volume automatically.
- If the team instead adopts a single-stage publish model, document it and still
  ensure review-only content never publishes until resolved, with resolution
  triggering publication. Record this as an owner decision (see §Decisions).

**1.C Self-healing revalidation (GAP-ING-003).**
- Add a bounded job that re-checks items rejected for missing evidence (e.g.,
  missing artist) against available evidence sources and, when evidence appears,
  re-evaluates and can promote. In Phase 1, evidence sources are what exists
  (tags/sidecars/match decisions); it must integrate with Phase 3 providers when
  available.

**1.D Library topology (GAP-LIB-001).**
- Extend the volume/library model with the typed roots needed for the workflows
  above (at minimum: inbound vs staging vs storage; plus auxiliary roots as they
  are needed by later phases: templates/themes/podcasts/user-images). Keep the
  existing `StorageVolume` concept; add a type discriminator and any migration.

### Contract / DB
- Migration(s): discovery watermark/dedupe table, readiness state, library type
  discriminator. Forward-only, no binary columns.
- OpenAPI: discovery status endpoint(s), manual scan trigger, per-release process
  action response shapes; regenerate all consumers.

### Testing
- Unit: directory enumeration bounds, readiness detection, dedupe/idempotency,
  restart reconstruction, batch caps, error paths (unreadable dir, symlink escape,
  partial copy).
- Integration: enqueue-on-discovery with no manual trigger; re-discovery yields no
  duplicates; interrupted discovery resumes; a not-ready release is not processed
  until files settle.
- Real-stack: `scripts/dev` — copy a synthetic release into inbound, wait for
  automatic discovery→ingest→publish, confirm searchable + streamable with zero
  manual API calls; drop two releases, partial copy, restart mid-flight; verify
  review path for an intentionally malformed release.

### System documentation
- `design/` architecture note describing the discovery/scheduling mechanism,
  readiness semantics, dedupe keys, and the staging/promotion model.

### User documentation
- Rewrite the ingestion section of `docs/operations.md` and the component API
  docs: how inbound discovery works, expected timing, review workflow, manual
  override.

### Exit criteria
- A release placed under `inbound/` is ingested with **no manual enqueue** in a
  real-stack test; incomplete copies are not processed; re-runs are idempotent;
  review items are resolvable and promote automatically on approval; `make check`
  green; contract regenerated.

### Risks / decisions
- Watch vs scheduled scan: choose based on portability (compose volumes, NAS).
  Owner decision needed on single-stage vs staging model (§Decisions).

---

## 2. Phase 2 — Operator Configuration & Processing Policy (foundation)

**Status:** Planned · **Priority:** P1 · **Replacement blocker:** Yes
**Objective:** Introduce a supported runtime-settings surface and move currently
hardcoded processing policy (conversion, magic cleanup, imaging, stream limits,
source disposition, upload validation, format set, blacklist) behind it. This
unblocks configurability across phases 3–9.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-OPS-004 | P1 | NET-ADM-002 | DB-backed, validated, audited runtime settings editor |
| GAP-MED-001 | P2 | NET-AUD-001 | Configurable conversion target (bitrate/rate/mode, enable/disable) |
| GAP-MED-002 | P2 | NET-AUD-002 | Configurable source disposition after ingest |
| GAP-META-001 | P2 | NET-META-002 | Configurable metadata "magic" cleanup rules |
| GAP-IMG-002 | P3 | NET-META-005 | Configurable imaging (min size, duplicate threshold, sizes) |
| GAP-MED-003 | P3 | NET-AUD-003 | Format set parity (WMA/AAC) or documented exclusion |
| GAP-MED-004 | P3 | NET-AUD-004 | Upload content validation against claimed type |
| GAP-MED-006 | P3 | NET-PLAY-006 | Configurable concurrent stream limits |
| GAP-OPS-008 | P3 | NET-ADM-008 | Email/IP blacklist enforced at auth |

### Prerequisites
- Phase 1 library topology (aux roots) where relevant; otherwise independent.

### Implementation workstreams
**2.A Runtime settings store (GAP-OPS-004).**
- Add a durable settings table + typed access layer + validation + audit, with
  precedence: DB value → env/file default → built-in default. Documented
  "takes effect immediately" vs "requires restart" per setting.
- Admin UI settings editor grouped by category, mirroring the C# settings
  experience in outcome (searchable keys, typed controls, validation, audit).
- CLI parity: list/get/set settings (see Phase 9 CLI, but expose the API here).

**2.B Processing policy in settings (GAP-MED-001/002, GAP-META-001, GAP-IMG-002,
GAP-MED-003, GAP-MED-004, GAP-MED-006).**
- Route conversion (`media/mod.rs` fixed 320/48k) through configurable policy;
  honor disable and preserve-original.
- Source disposition (keep/delete/move/residue) applied after successful ingest
  and reported.
- Configurable magic cleanup rule set (featuring removal, unwanted text,
  renumber, separators) applied during source describe/normalize; each change
  recorded as evidence.
- Imaging min-size/duplicate-threshold/size variants configurable.
- Format accept-set configurable (add WMA/AAC where tooling supports it, or a
  documented exclusion with a clear error).
- Upload validation validates claimed content type against inspected bytes.
- Concurrent stream limits (global/per-account) enforced in the stream path.

**2.C Blacklist (GAP-OPS-008).** Email/IP denylist enforced at sign-in and request
admission, with admin management and audit.

### Contract / DB
- Migration: `app_setting` (or equivalent) table; blacklist table; any
  discovery/format config rows. OpenAPI: settings CRUD, blacklist CRUD.
  Regenerate consumers.

### Testing
- Unit: precedence resolution, validation rejects, audit rows, conversion policy
  matrix, source-disposition state machine, magic rules, blacklist matching,
  stream-limit admission under concurrency.
- Integration: change a setting → behavior changes without redeploy; invalid value
  rejected; disable conversion preserves original; delete-original honored;
  stream cap refuses excess streams.
- Real-stack: edit conversion target in admin UI, ingest a synthetic non-MP3,
  verify stored output matches; toggle source deletion; exceed stream cap.

### System documentation
- `design/` settings model + precedence + audit; policy application points.

### User documentation
- New "Runtime settings" and "Processing policy" sections; conversion, magic,
  imaging, blacklist reference; migration of previously-env-only values.

### Exit criteria
- All listed behaviors controllable via the settings surface with documented
  effect timing; invalid values rejected; audit recorded; real-stack proves a
  live-setting change alters behavior; `make check` green.

### Risks / decisions
- Owner decision: which C# settings are mandatory vs intentionally dropped. The
  plan assumes all processing-relevant ones are restored; UI-only display settings
  may be deferred with justification.

---

## 3. Phase 3 — Metadata Enrichment & Artwork Providers

**Status:** Planned · **Priority:** P1 · **Replacement blocker:** Yes
**Objective:** Bring back external metadata/artwork enrichment on top of the new
provider boundary so ingest can validate/match rather than relying only on tags.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-META-002 | P1 | NET-META-008, NET-META-007, NET-META-009, NET-META-010 | Live provider(s) for validate/enrich + per-entity rescan + MB lookup DB |
| GAP-IMG-001 | P2 | NET-META-004 | Embedded artwork captured at ingest |
| GAP-IMG-003 | P2 | NET-IMG-002, NET-META-011, NET-REL-006 | Provider candidate image search + scheduled missing-image fill |

### Prerequisites
- Phase 2 settings/providers configuration surface; Phase 1 discovery (so
  enrichment happens during automatic ingest).

### Implementation workstreams
**3.A Provider adapter(s) (GAP-META-002).**
- Register at least one real metadata provider behind the existing
  provider boundary (`api/src/metadata.rs`, cache, budgets, circuit breaker),
  with credentials/allowlist via settings (Phase 2). Candidates from provider are
  evidence only; apply only on explicit/approved match (respecting lock/match
  decisions).
- Per-entity rescan action (artist/release/track) issuing a provider query and
  updating candidate evidence; expose in admin UI + API.
- MusicBrainz local lookup DB build/update job (if the C# DecentDB-equivalent path
  is retained) or documented equivalent; integrate with revalidation (Phase 1.C).

**3.B Embedded artwork (GAP-IMG-001).** During ingest, extract embedded art per
policy and attach to release/track as artwork revision (validated, deduped).

**3.C Image provider search + housekeeping (GAP-IMG-003).**
- Candidate image search returning options for an operator to pick (vs the current
  single-URL fetch).
- Scheduled job that proposes/fills missing artist/release images within
  allowlist/circuit limits; operational report of outcomes.

### Contract / DB
- Migration: provider cache/snapshot rows, provider config, image candidate
  records if needed. OpenAPI: rescan, image-search, provider admin. Regenerate.

### Testing
- Unit: provider response normalization, match-decision gating, cache TTL/budget,
  circuit breaker, embedded-art extraction bounds, image candidate ranking.
- Integration: provider failure never publishes bad metadata; approved match
  applies; rescan updates evidence; embedded art attaches; housekeeping proposes
  missing art.
- Real-stack: with a controlled provider fixture, ingest a release, confirm
  enrichment; run rescan; confirm embedded art served; run housekeeping.

### System documentation
- `design/` provider boundary, evidence-vs-write separation, allowlist/circuit
  policy, MB DB lifecycle.

### User documentation
- Provider configuration (credentials/allowlist), enrichment/rescan workflow,
  artwork acquisition, and what happens on provider failure.

### Exit criteria
- At least one real provider path enriches/validates during automatic ingest; a
  bad provider response never publishes incorrect canonical data; rescan and
  image acquisition work; `make check` green.

### Risks / decisions
- Provider terms/credentials are external. If no provider may be integrated,
  this phase becomes a documented owner decision (see §Decisions) — but the gap
  stays open until decided.

---

## 4. Phase 4 — Playback, Transcoding & Client Compatibility

**Status:** Planned · **Priority:** P1 · **Replacement blocker:** Yes (compat)
**Objective:** Serve lower-bitrate/multi-device clients, restore the declared
OpenSubsonic/Jellyfin/native surface, and decide + deliver the listener playback
surface (web player if required).

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-MED-005 | P1 | NET-AUD-005, NET-PLAY-005 | On-the-fly transcode + per-device transcoding profiles |
| GAP-COMP-001 | P1 | NET-COMP-001, NET-SRCH-006 | OpenSubsonic surface matches declared matrix |
| GAP-COMP-002 | P2 | NET-COMP-002 | Jellyfin subset meets qualified clients |
| GAP-COMP-003 | P2 | NET-COMP-003 | Native API covers required journeys |
| GAP-CLIENT-001 | P2 | NET-BRW-001, NET-BRW-002, NET-PLAY-001, NET-USR-004 | Listener web player/dashboard/browse (or approved client-only model) |
| GAP-CLIENT-002 | P3 | NET-PLAY-002, NET-PLAY-003, NET-PLAY-004 | Play queue, equalizer, playback settings |
| GAP-CAT-004 | P2 | NET-TRK-003 | Lyrics delivery (native + getLyrics) |
| GAP-CAT-001 | P3 | NET-TRK-005 | Native random-songs endpoint |

### Prerequisites
- Phase 2 settings (transcoding policy, stream limits).

### Implementation workstreams
**4.A Transcoding + device profiles (GAP-MED-005).**
- Serve a transcoded stream at a requested/derived target (codec/bitrate/rate)
  using installed ffmpeg, with correct range/seek semantics and content validators
  distinct from the stored asset. Per-account device profiles select defaults.

**4.B Compatibility surface (GAP-COMP-001/002/003).**
- Implement the OpenSubsonic operations the product declares in its support
  matrix that are currently "unsupported": at minimum the ones clients depend on
  (play queue save/get, bookmarks, lyrics, shares, similar, top songs, search2,
  getSong, getMusicDirectory, radio, jukebox-lite if in scope, user mgmt subset),
  or explicitly narrow the declared matrix and document it.
- Bring Jellyfin music subset to the qualified client set.
- Fill native API gaps required by supported clients.

**4.C Listener surface decision + delivery (GAP-CLIENT-001, GAP-CLIENT-002).**
- If an in-product listener web UI is required: deliver player + dashboard +
  browse + pinning + queue/equalizer/playback settings in a listener-facing app
  (separate from admin). If the owner approves client-only playback, document it,
  and qualify supported external clients instead.
- Play queue persistence, equalizer presets, playback settings API/UI.

**4.D Lyrics (GAP-CAT-004)** and **native random (GAP-CAT-001).**

### Contract / DB
- Migration: device profiles, play queue, equalizer presets, lyrics source,
  transcode cache metadata if persisted. OpenAPI: transcode params, queue,
  equalizer, profiles, lyrics, random, compat additions. Regenerate + drift-check.

### Testing
- Unit: transcode parameter derivation, profile resolution, range math on
  transcoded output, compat dispatch coverage vs declared matrix, queue ordering,
  lyrics formatting, random distribution bounds.
- Integration: OpenSubsonic matrix coverage test (each declared op returns valid
  response; non-declared returns clear unsupported); transcode returns valid audio;
  device profile applied.
- Real-stack: play a track via transcode at a lower bitrate and via a Jellyfin/
  OpenSubsonic client; save/restore play queue; fetch lyrics; if web player
  delivered, browse+play in browser.

### System documentation
- `design/` compatibility-matrix authority, transcode pipeline, device-profile
  resolution, listener-UI decision record (ADR if it changes architecture).

### User documentation
- Supported client matrix (exact), transcoding/device-profile guidance, lyrics,
  play queue/equalizer usage, and (if delivered) the web player.

### Exit criteria
- Transcoding works at requested targets; every declared compat op implemented and
  tested; native journeys complete; listener-surface decision recorded and
  delivered or explicitly approved as client-only; `make check` green.

### Risks / decisions
- Owner decision: built-in listener web UI vs client-only (GAP-CLIENT-001).
  Compatibility claims must not exceed what is tested.

---

## 5. Phase 5 — Listener State, Duplicates & Sharing Fidelity

**Status:** Planned · **Priority:** P2 · **Replacement blocker:** No
**Objective:** Preserve listener state at C# granularity and restore catalog
reconciliation (artist/release merge, duplicate finders) and share analytics.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-FAV-001 | P2 | NET-CAT-001, NET-CAT-002, NET-CAT-003, NET-FAV-001, NET-FAV-002, NET-FAV-003 | Album/artist/genre favorites, ratings, dislikes (or approved Track-only + migration) |
| GAP-DUP-001 | P2 | NET-DUP-001, NET-DUP-003, NET-DUP-004 | Artist merge + duplicate finders |
| GAP-DUP-002 | P2 | NET-DUP-002 | Release merge with conflict report |
| GAP-SHR-001 | P3 | NET-SHR-003 | Share visit tracking |

### Prerequisites
- Phase 1 merge/journal infrastructure (track merge exists) extended; Phase 2
  settings for any behavior toggles.

### Implementation workstreams
**5.A Entity-level listener state (GAP-FAV-001).**
- Add album/artist/genre favorite/rating/dislike (or the approved Track-only
  model), with migration of existing C# state via Phase 9/portability. Ensure
  merge (5.B) transfers state.

**5.B Artist & release merge + finders (GAP-DUP-001/002).**
- Artist merge endpoint + album/relation reconciliation + journal entry.
- Release merge with conflict detection/report (reuse the existing
  `AlbumMergeConflictType`-equivalent semantics).
- Duplicate finders (artist, directory) surfacing candidates for review.

**5.C Share visit tracking (GAP-SHR-001).** Count public-share visits, cap rate,
report in reporting.

### Contract / DB
- Migration: entity favorites/ratings tables or extended state; merge journal
  kinds for artist/release; share visit counters. OpenAPI: entity favorite/rating,
  artist/release merge, finders, share analytics. Regenerate.

### Testing
- Unit: state transfer on merge, conflict classification, favorite granularity,
  visit-count idempotency.
- Integration: merge two artists/releases preserves albums/membership/favorites;
  finders list candidates; share visits counted.
- Real-stack: create duplicate artists/releases with fixtures, merge, verify
  catalog and listener state; favorite an album/artist/genre; view share counts.

### System documentation
- `design/` listener-state model (granularity) + merge semantics for artist/release.

### User documentation
- Favorites/ratings at album/artist/genre, administrator merge and duplicate
  tools, share analytics.

### Exit criteria
- Entity-level state persisted (or Track-only model approved with migration);
  artist/release merge + finders work; share visits counted; state preserved through
  merges; `make check` green.

### Risks / decisions
- Owner decision: Track-only vs entity-level favorites (GAP-FAV-001). If Track-only
  is approved, provide migration mapping and document the behavior change.

---

## 6. Phase 6 — Search, Discovery & Listening Surfaces

**Status:** Planned · **Priority:** P2/P3 · **Replacement blocker:** No
**Objective:** Round out discovery and listening UX: suggestions, similar items,
search history, recommendations, and a shared now-playing surface.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-SRCH-002 | P3 | NET-SRCH-003 | Search suggestions/autocomplete |
| GAP-SRCH-003 | P3 | NET-SRCH-004 | Similar songs/albums/artists |
| GAP-SRCH-004 | P3 | NET-SRCH-005 | Search history persistence |
| GAP-REC-001 | P3 | NET-REC-001, NET-REC-002 | Recommendations / similar discovery |
| GAP-LSN-001 | P3 | NET-BRW-003, NET-LSN-004 | Shared now-playing view |

### Prerequisites
- Phase 4 listener surface (for UI surfacing); search index from existing trigram/
  prefix indexes.

### Implementation workstreams
- Suggestions endpoint + UI.
- Similar-items computation (based on canonical relations/credits/genres) exposed
  native + compat `getSimilarSongs`.
- Persist search history; expose recent.
- Recommendations derived from listener state/history (bounded, explainable).
- Shared now-playing: a live view of current plays (respecting privacy), replacing
  the empty `getNowPlaying`.

### Contract / DB
- Migration: search history, now-playing snapshot if needed. OpenAPI: suggest,
  similar, recommendations, now-playing. Regenerate.

### Testing
- Unit: suggestion ranking, similarity bounds, recommendation guardrails, history
  retention, now-playing freshness.
- Integration: each endpoint returns sane results; privacy respected.
- Real-stack: type-ahead, similar discovery, recommendations, now-playing view.

### System documentation
- `design/` discovery/recommendation approach + privacy of now-playing.

### User documentation
- Search suggestions, similar/recommended content, now-playing page.

### Exit criteria
- All five surfaces delivered and tested; `make check` green.

---

## 7. Phase 7 — Product Feature Areas

**Status:** Planned · **Priority:** P2/P3 · **Replacement blocker:** No
**Objective:** Deliver the whole product areas currently absent, **or** obtain and
record explicit owner approval to drop them. This phase contains the most
owner-decision-sensitive items.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-REQ-001 | P2 | NET-REQ-001, NET-REQ-002, NET-REQ-003 | Missing-music requests + status + auto-completion |
| GAP-REC-002 | P2 | NET-REC-003 | Editorial charts/ranked lists + generated playlist + reports |
| GAP-POD-001 | P2 | NET-POD-001..008 | Podcast subscriptions/refresh/download/cleanup/recovery/OPML/playback |
| GAP-SRCH-001 | P2 | NET-SRCH-001 | Podcast search (follows podcasts) |
| GAP-RAD-001 | P3 | NET-RAD-001 | Internet radio stations |
| GAP-JB-001 | P3 | NET-PLAY-007 | Server-side jukebox (MPV/MPD) |
| GAP-PTY-001 | P3 | NET-PLAY-008 | Party mode collaborative sessions |

### Prerequisites
- Phase 2 settings; Phase 3 providers (charts/podcast discovery may use them);
  Phase 4 playback for jukebox/party.

### Implementation workstreams (each area is its own sub-workstream; agent may
execute independently once prerequisites met)
**7.A Requests.** Entity + status workflow + comments + participants + UI/API +
auto-completion on album add (event-driven).
**7.B Editorial charts.** Chart entity, CSV import, album linking (respecting
manual links), generated playlist, ranked/missing reports, chart images.
**7.C Podcasts.** Channels/episodes, refresh/download/cleanup/recovery jobs,
discovery (directory search), OPML import/export, playback with bookmarks/history,
quotas/retention; podcast search (7.D).
**7.D Radio.** Station CRUD + streaming + OpenSubsonic internetRadio.
**7.E Jukebox.** Backend abstraction (MPV/MPD) + queue/controls + OpenSubsonic
jukeboxControl.
**7.F Party mode.** Sessions, participants, revision-controlled queue, roles,
moderation, playback endpoints, audit.

### Contract / DB
- Migrations per area (requests, charts, podcasts, radio, jukebox, party).
  OpenAPI per area; regenerate. Party/jukebox may be gated by settings flags.

### Testing
- Unit per area (status transitions, auto-completion matching, CSV linking,
  feed parsing/SSRF guards, retention policy, station CRUD, queue revision,
  moderation rules).
- Integration + real-stack per area (create request→ingest match→auto-complete;
  import chart→link→generate playlist→reports; subscribe podcast→refresh/download/
  play; add radio→play; jukebox command; party session flow).

### System documentation
- `design/` per area; SSRF/robustness notes for podcasts; jukebox backend
  requirements; party privacy.

### User documentation
- Per-area operator and listener docs; enabled-by-default states; quota/retention.

### Exit criteria
- Each in-scope area fully delivered and tested, **or** explicitly recorded as an
  owner-approved removal with rationale; `make check` green.

### Risks / decisions
- Large scope. Owner decisions required on which areas are in replacement scope
  (§Decisions). Do not implement-and-hide; either deliver or record removal.

---

## 8. Phase 8 — Administration, Access Control, Onboarding & Extensibility

**Status:** Planned · **Priority:** P2 · **Replacement blocker:** No
**Objective:** Restore group-based access control, an in-product onboarding
wizard, custom themes, and event scripting (if retained).

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-ACC-001 | P2 | NET-LIB-004, NET-USR-002 | User groups + per-library access control |
| GAP-OPS-001 | P2 | NET-INST-001 | In-product onboarding wizard |
| GAP-OPS-006 | P3 | NET-ADM-006 | Custom theme packs |
| GAP-OPS-007 | P2 | NET-ADM-007, NET-ADM-009 | Event scripting hooks + editor (or approved removal) |

### Prerequisites
- Phase 1 library topology (per-library ACL targets); Phase 2 settings.

### Implementation workstreams
**8.A Access control (GAP-ACC-001).** User groups, membership, per-library access
granted to groups; enforce across browse/search/stream/native/compat. Admin UI to
manage.

**8.B Onboarding wizard (GAP-OPS-001).** Guided first-run flow (system checks,
libraries, base URL/site name/secret, admin) replacing script-only setup, while
keeping the CLI path.

**8.C Themes (GAP-OPS-006).** Theme-pack install/remove/validate/contrast +
selection; served to clients.

**8.D Event scripting (GAP-OPS-007).** Scripted hooks (discovery/auth/feature
access) with sandboxing, or explicit owner-approved removal. If retained, editor +
versioning + audit.

### Contract / DB
- Migration: groups, memberships, library ACL, theme packs, scripts. OpenAPI per
  area. Regenerate.

### Testing
- Unit: ACL evaluation precedence, group membership, wizard validation, theme
  validation/contrast, script sandbox limits.
- Integration: restricted library not visible to non-members; wizard completes
  setup; theme applied; script hook fires with documented semantics.
- Real-stack: multi-library with groups; onboarding from empty; install/select
  theme; run a scripted hook.

### System documentation
- `design/` access model (groups vs capabilities), onboarding flow, theming,
  scripting security model.

### User documentation
- Access-control setup, onboarding, theming, scripting.

### Exit criteria
- Group ACL enforced end-to-end; onboarding works in-product; themes usable;
  scripting delivered or removed by owner decision; `make check` green.

### Risks / decisions
- Owner decision: retain event scripting? Interacts with the capabilities model
  (avoid two parallel authorization systems — reconcile groups with capabilities).

---

## 9. Phase 9 — Diagnostics, Reporting, Config Portability, CLI & Long-tail

**Status:** Planned · **Priority:** P2/P3 · **Replacement blocker:** No
**Objective:** Restore operator diagnostics/reporting depth, configuration
export/import, offline CLI maintenance, and the remaining P3 long-tail polish.

### Gaps in this phase
| Gap | Priority | Baseline feature(s) | Outcome |
|-----|----------|---------------------|---------|
| GAP-OPS-002 | P2 | NET-REL-007, NET-CAT-004, NET-ADM-001, NET-REP-001, NET-REP-003 | Admin/editor statistics & reporting parity |
| GAP-OPS-003 | P2 | NET-AUTH-006, NET-ADM-004, NET-OPS-001 | Doctor diagnostics suite |
| GAP-OPS-005 | P2 | NET-ADM-003, NET-MIG-001 | Config/settings export-import |
| GAP-CLI-001 | P2 | NET-CLI-001, NET-OPS-003 | Offline CLI maintenance (scan/validate/rebuild/clean/config) |
| GAP-CAT-002 | P3 | NET-ART-003 | Artist-relations graph management |
| GAP-CAT-003 | P3 | NET-ART-007 | Admin artist delete |
| GAP-CAT-005 | P3 | NET-TRK-004 | Audio features (BPM/analysis) |
| GAP-IMG-004 | P3 | NET-IMG-003, NET-USR-003 | User avatars |
| GAP-LSN-002 | P2 | NET-LSN-002 | Last.fm scrobbling |

### Prerequisites
- Phase 2 settings (export/import target); Phase 1/3 for scan/doctor signals.

### Implementation workstreams
- **Diagnostics (GAP-OPS-003):** doctor-style checks (ffmpeg, disk, DB latency,
  mail, scheduler, storage, provider, secret strength) with pass/fail + remediation.
- **Reporting (GAP-OPS-002):** fill editor/admin stats gaps (album-status, share
  views, library/plays/searches dashboards) and CLI stats equivalents.
- **Config portability (GAP-OPS-005):** export/import settings+libraries with
  secret redaction/re-supply, round-trip tested.
- **Offline CLI (GAP-CLI-001):** local maintenance commands (scan/validate/
  rebuild/clean/config get-set/backup export) operating on DB/filesystem, with the
  same safety/confirmation model as the API CLI.
- **Long-tail:** artist relations (GAP-CAT-002), admin artist delete (GAP-CAT-003),
  audio features/BPM (GAP-CAT-005), user avatars (GAP-IMG-004), Last.fm scrobbling
  (GAP-LSN-002).

### Contract / DB
- Migration: audio features, avatars owner kind, scrobble session, config
  export schema. OpenAPI: diagnostics, reports additions, config import/export,
  relations, audio features, avatars, scrobble auth. Regenerate.

### Testing
- Unit: each doctor check, config round-trip/redaction, CLI command safety/exit
  codes, relations, audio-feature filters, avatar validation, Last.fm submission
  retry.
- Integration + real-stack: run doctor, export→import config into fresh install,
  offline scan/validate/rebuild, Last.fm fixture submission.
- Full parity reconciliation re-run (see §Verification).

### System documentation
- `design/` diagnostics, config portability, offline maintenance safety.

### User documentation
- Diagnostics, reporting, config export/import, offline maintenance CLI, Last.fm,
  avatars, artist tools.

### Exit criteria
- Diagnostics/reporting/config-portability/offline-CLI delivered; long-tail items
  delivered; full parity reconciliation shows the intended coverage; `make check`
  green.

---

## 10. Verification & parity re-measurement (after each phase, mandatory at end)

- Re-run the parity review matrix generation against the current tree and record
  updated classifications per gap.
- A gap moves to **Done** only when its acceptance criteria are demonstrated in a
  real-stack test and its matrix row is EQUIVALENT/IMPROVED (or an approved change
  is recorded).
- Publish a coverage delta in `design/STATUS.md` (equivalent/improved/total,
  remaining by priority) with the same honesty rules as the review: no partial
  credit, no counting client-supplied capability as verified without client
  qualification.
- Contract and version checks (`make contracts-check`, `make versions`) stay green.

Suggested completion gates:
- **Replacement candidate gate:** Phase 1 + 2 + 3 + 4 complete (all P1/P0 blockers
  closed) → suitable for a controlled migration-pilot evaluation, not production.
- **Full-parity gate:** all phases Done or every remaining gap recorded as an
  owner-approved removal → candidate for functional replacement claim.

---

## 11. Cross-cutting: decisions required from the owner

These are product-policy decisions; the plan does **not** decide them. Each blocks
or shapes its phase.

| # | Decision | Blocks / shapes | Default if undecided |
|---|----------|-----------------|----------------------|
| D1 | Single-stage publish vs curated staging review→promotion | Phase 1 (GAP-ING-002) | Keep review-before-publish; implement promotion |
| D2 | Built-in listener web UI vs client-only playback | Phase 4 (GAP-CLIENT-001) | Implement minimal web player; qualify clients |
| D3 | Track-only listener state vs album/artist/genre favorites | Phase 5 (GAP-FAV-001) | Implement entity-level + migration |
| D4 | Replacement scope for podcasts/radio/jukebox/party/requests/charts | Phase 7 | Deliver all; owner may remove individually |
| D5 | Retain event scripting? | Phase 8 (GAP-OPS-007) | Deliver sandboxed hooks |
| D6 | Which C# settings are mandatory vs dropped | Phase 2 | Restore all processing-relevant settings |
| D7 | External metadata provider to integrate (terms/credentials) | Phase 3 | Integrate one; else phase blocked on decision |

---

## 12. Gap → phase traceability (all 53)

Every discovered gap appears exactly once above. Index:

- **Phase 1:** GAP-ING-001, GAP-ING-002, GAP-ING-003, GAP-LIB-001
- **Phase 2:** GAP-OPS-004, GAP-MED-001, GAP-MED-002, GAP-META-001, GAP-IMG-002,
  GAP-MED-003, GAP-MED-004, GAP-MED-006, GAP-OPS-008
- **Phase 3:** GAP-META-002, GAP-IMG-001, GAP-IMG-003
- **Phase 4:** GAP-MED-005, GAP-COMP-001, GAP-COMP-002, GAP-COMP-003,
  GAP-CLIENT-001, GAP-CLIENT-002, GAP-CAT-004, GAP-CAT-001
- **Phase 5:** GAP-FAV-001, GAP-DUP-001, GAP-DUP-002, GAP-SHR-001
- **Phase 6:** GAP-SRCH-002, GAP-SRCH-003, GAP-SRCH-004, GAP-REC-001, GAP-LSN-001
- **Phase 7:** GAP-REQ-001, GAP-REC-002, GAP-POD-001, GAP-SRCH-001, GAP-RAD-001,
  GAP-JB-001, GAP-PTY-001
- **Phase 8:** GAP-ACC-001, GAP-OPS-001, GAP-OPS-006, GAP-OPS-007
- **Phase 9:** GAP-OPS-002, GAP-OPS-003, GAP-OPS-005, GAP-CLI-001, GAP-CAT-002,
  GAP-CAT-003, GAP-CAT-005, GAP-IMG-004, GAP-LSN-002

Count check: 4 + 9 + 3 + 8 + 4 + 5 + 7 + 4 + 9 = **53**. ✔

Reconciliation with the review's priority totals (P0=1, P1=5, P2=26, P3=21) is
maintained by the gap register; this plan orders the work, it does not re-scope it.

---

## 13. Status tracking convention

When an agent works a phase, update its row in §0 and the gap rows in this file:
- Set phase **Status** to `In progress`; note the gaps in flight.
- On completion, set `Done` only after §10 verification for that phase and
  `make check` green; otherwise leave `In progress` with a plain-language blocker.
- Never mark `Done` on unit tests alone; real-stack/workflow evidence and contract
  regeneration are required.
- Record owner decisions (D1–D7) inline when made, with date and approver.
