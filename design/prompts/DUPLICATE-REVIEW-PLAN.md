# Ingestion Duplication Detection Remediation Plan

> **Document role:** Coding-agent execution prompt and phased remediation plan for
> resolving the defects, seams, and coverage gaps identified in the 2026-12-09
> ingestion duplication detection review.

## Phase map and status

| Phase | Track | Status | Depends on | Required result |
|---|---|---|---|---|
| DR-00 — Baseline check and Proposed ADRs | Governance / ADRs | NOT STARTED | — | Verified baseline, allocated next global ADR IDs, `Proposed` ADRs written and indexed, `scripts/adr.py check` green, owner approval requested for Track B |
| DR-01 — Fix ADR-0056 lossless quality comparison asymmetry | Track A (Bug fix) | NOT STARTED | DR-00 (baseline) | `track_asset_quality` and `melodee_asset_quality_score` respect lossless `source_lineage`; lossless-vs-lossless re-ingest no longer loops |
| DR-02 — Fix ADR-0056 counters, fencing, post-swap records, quarantine & addition race | Track A (Bug fix) | NOT STARTED | DR-01 | Auto-ingest consumes completed `replace`/`merge` drops; `swap_preferred_asset` is fenced and records quality/fingerprint; quarantine errors handled; `next_addition_position` race-safe |
| DR-03 — Restore ADR-0018 exact-byte reuse fast path | Track A (Bug fix) | NOT STARTED | DR-02 | Unique compatible `[owner]` MP3 re-import short-circuits via `ensure_membership`, reports `TrackAction::Reused`, increments `WORK.record_exact_reuse()` |
| DR-04 — Fix retro-fold ops script defects | Track A (Bug fix) | NOT STARTED | DR-01 | `fold-duplicate-releases.sh` partitions `row_number()` by `disc_number` and handles/surfaces `replace_candidates` safely |
| DR-05 — Same-slot quality upgrade & non-MP3 source-digest reuse | Track B (ADR-gated) | BLOCKED (awaiting owner acceptance of Proposed ADR-A & ADR-B) | DR-00 (Accepted), DR-03 | Same-slot higher-quality re-ingest upgrades `preferred_asset_id`; non-MP3 identical bytes skip decode/FFmpeg via source digest tracking |
| DR-06 — Track edition-suffix folding & extended release edition folding | Track B (ADR-gated) | BLOCKED (awaiting owner acceptance of Proposed ADR-C & ADR-D) | DR-00 (Accepted), DR-05 | Conservative Track canonical match key stops remaster duplicates appending as additions; extended release suffix/reissue/normalization rules applied |
| DR-07 — Integrated verification and truthful handoff | Verification | NOT STARTED | DR-01–DR-06 (as approved) | Full test suites, ADR/contract/API gates executed, truthful completion ledger reported |

Status vocabulary: `NOT STARTED`, `IN PROGRESS`, `IMPLEMENTED`, `VERIFIED`, or `BLOCKED` with a precise dependency. Never mark a phase `VERIFIED` from code inspection alone; record exact commands and literal test outcomes.

---

## 1. Purpose and agent execution contract

You are executing a targeted remediation of Melodee's ingestion duplication
detection pipeline (`api/` and `scripts/ops/`). Follow these rules strictly:

1. **Read governing documents first:**
   - Root [`AGENTS.md`](../../AGENTS.md) and [`api/AGENTS.md`](../../api/AGENTS.md) (if present).
   - Authoritative ADR policy and full index: [`design/ADR/README.md`](../ADR/README.md) and [`design/ADR/0000-template.md`](../ADR/0000-template.md).
   - Decision register: [`api/design/DECISIONS.md`](../../api/design/DECISIONS.md).
   - Governing ADRs:
     - [`ADR-0004`](../ADR/0004-automatic-ingest.md) (Automatic ingestion)
     - [`ADR-0007`](../ADR/0007-canonical-catalog.md) (Canonical Catalog)
     - [`ADR-0009`](../ADR/0009-storage-and-ingestion.md) (Physical storage and recoverable ingestion)
     - [`ADR-0013`](../ADR/0013-quality-assessment.md) (MQS admission and independent reconciliation)
     - [`ADR-0016`](../ADR/0016-ecosystem-versioning.md) (API contract compatibility)
     - [`ADR-0018`](../ADR/0018-ingestion-pipeline-as-built.md) (Ingestion pipeline as built)
     - [`ADR-0051`](../ADR/0051-auto-ingest-quiescence-gate.md) (Auto-ingest quiescence gate)
     - [`ADR-0052`](../ADR/0052-membership-variant-conflict-review.md) (Membership slot variant conflicts)
     - [`ADR-0056`](../ADR/0056-auto-variant-conflict-resolution.md) (Auto-resolution of membership variant conflicts)
     - [`ADR-0058`](../ADR/0058-release-edition-folding.md) (Canonical release identity with edition-suffix folding)
2. **Respect ADR authority boundaries (mandatory):**
   - **Track A (`DR-01`–`DR-04`)** consists strictly of bug fixes and hardening that restore invariants already authorized by Accepted ADRs (`ADR-0018`, `ADR-0051`, `ADR-0056`, `ADR-0058`). Track A does **not** require new ADR acceptance before implementation, though an architectural impact assessment must still be recorded.
   - **Track B (`DR-05`–`DR-06`)** introduces new architectural decisions or amends Accepted ADRs. You MUST author each Track B ADR with `status: Proposed`, update `design/ADR/README.md`, pass `python3 scripts/adr.py check`, and **stop before implementing Track B production code** until the project owner explicitly accepts the relevant ADR(s).
   - **Never** set `status: Accepted` on a new ADR on the owner's behalf, and **never** edit `design/evidence/adr-governance/authorizations.json` for your own changes.
   - **Never** modify established Accepted ADR prose without explicit owner authorization; if an Accepted ADR is amended by a new Proposed ADR, record `amends: [ADR-XXXX]` on the Proposed record and do **not** add the reciprocal `amended_by` link to the Accepted record until the owner accepts the amendment.
3. **Preserve repository boundaries:**
   - Do not modify `melodee-android-app`, `meloamp`, or `melodee-net`.
   - Do not store binary objects in PostgreSQL.
   - Do not change `/api/v1` wire contracts unless explicitly required (none of the changes in this plan require a wire contract change; verify with `make contracts-check`).
   - Use only disposable test databases/volumes and synthetic media fixtures. Never touch the owner's real music library, NAS, or production database.
   - Inspect live source and `git status` before editing; preserve unrelated working-tree changes.
4. **Baseline numbering (re-verify against target branch before creating files):**
   - Highest observed ADR ID at plan creation: `ADR-0058` → next candidate IDs are `ADR-0059`–`ADR-0062`.
   - Highest observed SQL migration at plan creation: `api/migrations/0092_release_edition_folding.sql` → allocate forward from `0093` without overwriting or renumbering existing migrations.

---

## 2. Source baseline and verified defect inventory

Re-verify each file and line reference before editing:

| ID | Category | Location | Observed defect / gap | Governing ADR(s) |
|---|---|---|---|---|
| F-01 | Bug (Track A) | `api/src/ingest/pipeline.rs:1041-1051`, `api/src/store/ingest.rs:677-696`, `api/migrations/0092_release_edition_folding.sql:63-75` | `quality_of(&facts)` scores raw incoming codec (`flac` → tier 2), while `track_asset_quality` reads stored `media_asset.media_format` (always `mp3` → tier 1 for normalized lossless files) and ignores `source_lineage = 'verified_lossless'`. Incoming lossless always beats incumbent lossless. | ADR-0056 |
| F-02 | Bug (Track A) | `api/src/ingest/pipeline.rs:848-886`, `1051-1179`, `api/src/store/auto_ingest.rs:204-223`, `api/src/job_handlers.rs:1832-1842` | ADR-0056 `replace` and `merge` branches do not increment `effects.tracks_reused` (`replace` also omits `effects.assets_created` and `any_published = true`). Auto-ingest requires `tracks_created + tracks_reused == audio_files` to move a drop directory to `.consumed/`, so drops with `replace`/`merge` outcomes stall in `incoming/`. | ADR-0004, ADR-0051, ADR-0056 |
| F-03 | Bug (Track A) | `api/src/store/ingest.rs:707-791`, `api/src/ingest/pipeline.rs:1089-1112` | `swap_preferred_asset` does not accept or verify `AttemptFence` inside its transaction. After `swap_preferred_asset`, the pipeline skips `quality::record(...)` and `record_fingerprint_evidence(...)` for the new preferred asset. | ADR-0013, ADR-0018, ADR-0056 |
| F-04 | Bug (Track A) | `api/src/ingest/pipeline.rs:1892-1904` | `quarantine_variant_source` discards `create_dir_all` / `rename` errors (`let _ = ...`) while the caller still audits `"whack"` and closes variant reviews. Failed renames leave the losing file in `incoming/`. | ADR-0056 |
| F-05 | Bug (Track A) | `api/src/ingest/pipeline.rs:1142-1184`, `1926-1947`, `api/src/store/ingest.rs:655-670` | `next_addition_position` reads `MAX(position) + 1` outside the write transaction, creating a race window for `MembershipPositionTaken` when two jobs append additions to the same `(release_id, disc_number)`. | ADR-0056 |
| F-06 | Bug (Track A) | `api/src/ingest/pipeline.rs:787-888` | When `digest_owners` yields one compatible `[owner]` and there is no slot conflict, the pipeline falls through to `prepare_and_publish_task_verified`, `commit_track`, `quality::record`, `assign_observed_genres`, and `record_fingerprint_evidence` (`fpcalc`), reporting `TrackAction::Published` instead of `TrackAction::Reused` and never calling `WORK.record_exact_reuse()`. | ADR-0018 (C08) |
| F-07 | Bug (Track A) | `scripts/ops/fold-duplicate-releases.sh:255-292`, `371-406` | (a) `row_number() OVER (ORDER BY u.disc_number, u.position)` lacks `PARTITION BY u.disc_number`, leaving track-number gaps on disc 2+. (b) Matched tracks where the loser holds strictly higher-quality audio are counted as `replace_candidates` but never swapped before retiring the loser release, stranding better assets on retired rows. | ADR-0058 |
| F-08 | Architecture (Track B) | `api/src/ingest/pipeline.rs:1005`, `1235` | `slot_occupant.filter(\|occ\| target_track != Some(*occ))` skips ADR-0056 quality comparison whenever the incoming file resolves to the *same* Track at the *same* slot. `commit_track` uses `adopt_if_unset: true` (`COALESCE`), so re-ingesting an album in higher quality with the same track order never upgrades `preferred_asset_id`. | ADR-0018 (C04) vs ADR-0056 |
| F-09 | Architecture (Track B) | `api/src/ingest/pipeline.rs:610-630`, `1203`, `api/src/media/mod.rs:612-625` | `media_asset.content_digest` stores the *post-normalization* MP3 digest (`step.digest`), while `digest_owners` queries the *pre-normalization* `source_digest`. Re-importing an identical FLAC/WAV/M4A/OGG/OPUS always misses `digest_owners` and re-decodes + re-transcodes via FFmpeg. | ADR-0009, ADR-0018 (C08) |
| F-10 | Architecture (Track B) | `api/src/store/catalog.rs:1024-1069`, `api/src/store/ingest.rs:214-319` | Track identity uses raw `search_key(title)` without stripping remaster/edition suffixes. Remaster-tagged tracks (e.g., `"Vienna - 2008 Remaster"`) fail to match `"Vienna"` and are appended as duplicate `is_addition` tracks on the same release under ADR-0056. | ADR-0007, ADR-0056, ADR-0058 |
| F-11 | Architecture (Track B) | `api/migrations/0092_release_edition_folding.sql:16-51`, `api/src/store/catalog.rs:855-948` | (a) `melodee_canonical_release_key` only strips parenthesized `(...)` suffixes, missing `[Deluxe Edition]` and `- 2013 Remaster`. (b) Creation-time fold requires exact `original_year = incoming_year`, missing decorated reissues tagged with their reissue year. (c) First-ingested decorated release keeps its decorated title until manual ops normalization. | ADR-0058 |
| F-12 | Explicit Non-Goal | `api/src/media/fingerprint.rs`, `api/src/store/fingerprint.rs` | Chromaprint (`fpcalc`) fingerprints are stored post-commit and never queried during ingest. **Out of scope** for this plan unless the owner requests a separate acoustic-deduplication ADR. | ADR-0009, ADR-0013 |

---

## 3. Phase DR-00 — Baseline verification and Proposed ADRs

Execute DR-00 first. Before authoring any ADR:

1. Check `git status`, `git log -n 5`, and `design/ADR/README.md` to confirm the highest allocated ADR ID.
2. Copy [`design/ADR/0000-template.md`](../ADR/0000-template.md) directly into `design/ADR/` (flat layout, uppercase `ADR`, zero-padded 4-digit ID, kebab-case filename). Remove all template comments/placeholders and fill every mandatory body section (`## 1` through `## 14`).
3. Author the four **Proposed** ADRs below (using `status: Proposed`, `record_kind: decision`, `scope: component`, `components: [api]`, `date_accepted: null`, `decision_authority: null`, `decision_reference: null`, `status_authority: null`, `status_reference: null`).
4. Update the `<!-- ADR-INDEX:BEGIN -->` table in [`design/ADR/README.md`](../ADR/README.md) in the same change.
5. Run `python3 scripts/adr.py check` and verify it passes with zero errors.

### Proposed ADR-A (`ADR-0059` candidate): Same-slot preferred-audio quality upgrade

- **Filename:** `design/ADR/0059-same-slot-preferred-audio-upgrade.md`
- **Relationships:** `amends: [ADR-0018, ADR-0056]`, `related_adrs: [ADR-0009, ADR-0013, ADR-0052]`
- **Problem:** ADR-0056 auto-upgrades a Track's `preferred_asset_id` when a higher-quality duplicate collides with a *different* Track's slot, but a higher-quality re-ingest of the *same* Track at its *own* slot (`target_track == slot_occupant`) bypasses ADR-0056 and keeps the incumbent via ADR-0018's `adopt_if_unset: true`.
- **Alternatives to compare:**
  1. **Keep incumbent on same-slot re-ingest** (status quo) — inconsistent with owner's 2026-12-08/10 instruction ("better audio replaces").
  2. **Upgrade `preferred_asset_id` on same-slot re-ingest using the same ADR-0056 quality tuple (Recommended)** — when `target == TrackTarget::Existing(id)` and the incoming audio is strictly higher quality than the Track's current preferred asset (using lossless-lineage-aware comparison), publish and swap via fenced `swap_preferred_asset`, audit `ingest.audio_upgraded` (or `ingest.variant_resolved`), record MQS + fingerprint, and retain/quarantine losing source consistently. Ties and lower-quality inputs keep the incumbent without writing a redundant non-preferred asset.
  3. **Always store non-preferred assets and defer upgrade to a separate V23 calibration job** — wastes disk and FFmpeg CPU during library migration.
- **Proposed binding constraints:**
  - `C01`: Strictly higher-quality audio for an existing Track MUST upgrade `preferred_asset_id` atomically under `AttemptFence`, regardless of whether the arrival slot matched the Track or collided with another Track.
  - `C02`: Equal or lower-quality audio for an existing Track MUST NOT downgrade `preferred_asset_id` and MUST NOT publish a redundant asset object (reuse incumbent; quarantine or skip per drop policy).
  - `C03`: Every automatic preferred-asset upgrade MUST write an `operations_audit` entry naming the Track, old/new quality scores, and asset IDs, and MUST record MQS quality assessment and best-effort fingerprint evidence for the new asset.
  - `C04`: Upgrades MUST respect any active editorial audio/asset lock (if applicable) and MUST never alter canonical Track identity or membership position.

### Proposed ADR-B (`ADR-0060` candidate): Pre-normalization source digest tracking for exact-byte reuse

- **Filename:** `design/ADR/0060-source-digest-exact-byte-reuse.md`
- **Relationships:** `refines: [ADR-0009, ADR-0018]`, `related_adrs: [ADR-0056]`
- **Problem:** `media_asset.content_digest` records the SHA-256 of the *published* MP3 bytes. For non-MP3 sources (FLAC, WAV, M4A, OGG, OPUS), `source_digest != step.digest`, so re-importing identical non-MP3 bytes misses `digest_owners` and repeats full decode + FFmpeg transcoding.
- **Alternatives to compare:**
  1. **Status quo (published digest only)** — fast only for preserved MP3s; wastes CPU on FLAC re-imports.
  2. **Record `source_digest` on `media_asset` or a dedicated `media_asset_source_digest` lookup table (Recommended)** — add a normalized lookup table `media_asset_source_digest (digest_algorithm, source_digest, media_asset_id, created_at)` (or nullable `source_digest` column + index on `media_asset`; a small join table cleanly supports multiple distinct source files that normalize to the same MP3 asset and avoids mutating immutable asset rows). `catalog::digest_owners` checks both `media_asset.content_digest` and `media_asset_source_digest.source_digest`.
  3. **Cache transcoded bytes in a temporary scratch store** — fragile across container restarts and violates single-source-of-truth storage boundary.
- **Proposed binding constraints:**
  - `C01`: When a non-MP3 source is normalized and committed, its verified pre-normalization `(digest_algorithm, source_digest)` MUST be recorded against the committed `media_asset_id` in the same transaction.
  - `C02`: `digest_owners` MUST match both published `content_digest` and recorded `source_digest` for non-retired Tracks; semantic compatibility (`title_key` + exact `primary_artist_ids`) MUST still be verified before reuse.
  - `C03`: A unique compatible `[owner]` match on `source_digest` MUST skip full decode, FFmpeg normalization, and disk re-publication, reusing the existing `media_asset_id` via `ensure_membership`.
  - `C04`: No binary data is stored in PostgreSQL; only digest text and scalar source metadata.

### Proposed ADR-C (`ADR-0061` candidate): Canonical Track title edition-suffix folding

- **Filename:** `design/ADR/0061-track-edition-suffix-folding.md`
- **Relationships:** `refines: [ADR-0007, ADR-0056, ADR-0058]`
- **Problem:** Release titles strip edition suffixes (ADR-0058), but Track titles do not. Reissues with `"Song Title - 2013 Remaster"` or `"Song Title (Remastered)"` fail to match canonical `"Song Title"`, causing ADR-0056 to append them as duplicate `is_addition` tracks on the same release.
- **Alternatives to compare:**
  1. **Status quo (exact `title_key` only)** — duplicates remastered tracks as end-of-album additions whenever tags include remaster suffixes.
  2. **Separate `canonical_title_key` generated column on `track` with a strictly conservative remaster/edition-only strip function (Recommended)** — mirror ADR-0058's generated-column pattern (`melodee_canonical_track_key(title_key)`):
     - **Strip only**: trailing parenthesized, bracketed, or dash-separated remaster/mastering tags (`remaster(ed)`, `YYYY remaster(ed)`, `mono/stereo remaster`, `reissue`, `bonus track`, `album version`, `LP version`, `original version`, `24-bit`, `hi-res`, `SHM`).
     - **NEVER strip** (must remain distinct canonical Tracks per D09 / ADR-0007): `live`, `acoustic`, `unplugged`, `concert`, `tour`, `remix`, `mix`, `dub`, `edit`, `radio edit`, `extended`, `demo`, `instrumental`, `karaoke`, `a cappella`, `cover`, `reprise`, `part`/`pt`, `medley`, `alternate`, `session`, `bbc`, `mtv`.
     - Match `track_candidates` and `digest_owners` compatibility on `canonical_title_key` + exact `primary_artist_ids` (exact `title_key` preferred when unambiguous). Never expose `canonical_title_key` on the wire.
  3. **Fuzzy/Levenshtein title matching** — unacceptable false-merge risk (e.g., `"Part 1"` vs `"Part 2"`).
- **Proposed binding constraints:**
  - `C01`: Track canonical matching MUST preserve distinct identities for live, acoustic, remix, demo, instrumental, radio/extended edit, and numbered-part variants.
  - `C02`: `canonical_title_key` on `track` MUST remain internal and MUST NOT appear in any `/api/v1` wire schema.
  - `C03`: Matching MUST still require the exact sorted `primary_artist_ids` set; featured artists remain excluded from identity.
  - `C04`: Ambiguity (`≥2` matching canonical Tracks) MUST still route to `ingest.identity_ambiguous` review rather than guessing.

### Proposed ADR-D (`ADR-0062` candidate): Extended release edition folding and creation-time studio-title normalization

- **Filename:** `design/ADR/0062-extended-release-edition-folding.md`
- **Relationships:** `amends: [ADR-0058]`, `related_adrs: [ADR-0056]`
- **Problem:** Three gaps remain in ADR-0058: (1) `melodee_canonical_release_key` only strips `(...)` and misses `[Deluxe Edition]` and `- 2013 Remaster`; (2) decorated reissues tagged with a later reissue year (e.g., `"The Stranger (30th Anniversary Edition)"`, `2008` vs `"The Stranger"`, `1977`) bypass the `original_year = $4` guard and create duplicate releases; (3) if the decorated edition is ingested first, the Release keeps its decorated display title until manual ops normalization.
- **Alternatives to compare:**
  1. **Keep ADR-0058 as-is** — bracket/dash editions and reissue-year-tagged deluxe drops continue creating duplicates.
  2. **Extend `melodee_canonical_release_key` to `(...)`, `[...]`, and ` - <edition>` + normalize display title on creation + handle reissue-year folding explicitly (Recommended, with owner decision required on reissue-year relaxation)** — specifically ask the owner to confirm two sub-decisions:
     - **Sub-decision D1 (Vocabulary):** Extend stripping to `[...]` and trailing ` - <edition/remaster>` while keeping performance markers (`live`, `acoustic`, `unplugged`, `concert`, `tour`, `soundtrack`, `ost`) protected.
     - **Sub-decision D2 (Reissue-year guard):** Either (a) keep strict `original_year = incoming_year` for creation-time fold and rely on an operator-invoked reissue fold, OR (b) allow creation-time fold across years **only** when the incoming title carries an explicit edition/reissue/remaster suffix *and* `incoming_year > existing.original_year` (never folding two clean studio titles with different years, e.g., self-titled albums from different decades).
     - **Sub-decision D3 (Creation-time title normalization):** When creating a brand-new Release whose title carries a strippable edition suffix, store the clean studio display title immediately (recording the raw observed title in audit/provenance).
- **Proposed binding constraints:**
  - `C01`: Performance markers MUST remain protected from stripping across all delimiter forms (`(...)`, `[...]`, `- ...`).
  - `C02`: Two undecorated releases with different `original_year` MUST NEVER fold automatically.
  - `C03`: Every creation-time fold and title normalization MUST be audited in `operations_audit` and respect editorial `title` / `original_year` locks.
  - `C04`: No `/api/v1` wire schema change.

---

## 4. Track A — Bug fixes restoring Accepted ADR invariants (DR-01 to DR-04)

Track A can be implemented immediately after DR-00 baseline checks. Keep commits cleanly scoped per phase or logically grouped.

### Phase DR-01 — Fix ADR-0056 lossless quality comparison asymmetry (F-01)

**Target files:**
- `api/src/store/ingest.rs` (`track_asset_quality`)
- `api/src/ingest/pipeline.rs` (`quality_tier`, `quality_of`, `incumbent_score` around lines 1041–1051 and 1858–1875)
- `api/migrations/0093_quality_score_lineage.sql` (or next free migration number) — update `melodee_asset_quality_score` if needed, or add an overloaded / updated SQL function taking `source_lineage` so `fold-duplicate-releases.sh` stays consistent with Rust.

**Exact requirements:**
1. Update `ingest_store::track_asset_quality` to also select `a.source_lineage` (and optionally `a.media_format`, `a.bitrate_kbps`, `a.sample_rate_hz`).
2. Define a single, clear Rust helper (e.g., `incumbent_quality(format: &str, lineage: Option<&str>, bitrate_kbps: i32, sample_rate_hz: i32) -> (u8, u32, u32)`) such that:
   - If `lineage == Some("verified_lossless")` OR `quality_tier(format) == 2`, the tier is `2` (lossless).
   - Otherwise use `quality_tier(format)` (`1` for lossy, `0` for unknown).
3. Also normalize how bitrate/sample-rate are compared when both incumbent and incoming are lossless:
   - Because a stored lossless file was transcoded to MP3 320 kbps / 48 kHz (`bitrate_kbps = 320`, `sample_rate_hz = 48000`), while an incoming raw FLAC reports e.g. `bitrate_kbps = 950`, `sample_rate_hz = 44100`, comparing raw FLAC bitrate (`950`) against normalized MP3 bitrate (`320`) would **still** make every incoming FLAC beat every stored FLAC!
   - **Fix:** For tier `2` (lossless) comparison in `quality_of(&facts)` vs `incumbent_quality(...)`, compare `(tier, effective_bitrate, sample_rate_hz)` where a lossless source normalized to Melodee's target profile (MP3 320k CBR @ 48 kHz) has a canonical post-normalization ceiling `(2, 320, 48000)` — OR cap lossless bitrate comparison at `320` (and sample rate at `48000`) when the storage policy normalizes non-MP3 to MP3 320k @ 48 kHz (D17), so two lossless rips tie at `(2, 320, 48000)` and the **incumbent wins on tie** (ADR-0056 stability rule).
   - Document this invariant clearly in code comments and unit tests!
4. Update `melodee_asset_quality_score` in a forward migration (or add `melodee_asset_quality_score_v2` / `CREATE OR REPLACE FUNCTION` with default `source_lineage text DEFAULT NULL`) so SQL comparisons in `fold-duplicate-releases.sh` agree with Rust:
   - `source_lineage = 'verified_lossless'` → tier `2` (capped at target profile bitrate/sample rate if normalized).
5. **Tests (required):**
   - Unit tests for `quality_of` vs `incumbent_quality`:
     - Incoming FLAC vs incumbent normalized-from-FLAC (`media_format = "mp3"`, `source_lineage = "verified_lossless"`, `320`, `48000`) → **tie** (incumbent wins, no swap).
     - Incoming FLAC vs incumbent lossy MP3 320k (`source_lineage = "verified_encoded"`) → **incoming wins** (tier 2 > tier 1).
     - Incoming MP3 320k vs incumbent MP3 128k → **incoming wins**.
     - Incoming MP3 128k vs incumbent MP3 320k → **incumbent wins**.
   - Integration test in `api/tests/ingest.rs`: ingest a FLAC, then re-ingest a different FLAC for the same song colliding on a slot → verify incumbent is kept and losing file is quarantined (no swap).

---

### Phase DR-02 — Fix ADR-0056 counters, fencing, post-swap records, quarantine & addition race (F-02, F-03, F-04, F-05)

**Target files:**
- `api/src/ingest/pipeline.rs`
- `api/src/store/ingest.rs`
- `api/tests/ingest.rs`
- `api/tests/auto_ingest.rs` (or wherever `suite:auto_ingest` lives)

**Exact requirements:**
1. **Fix effect counters for auto-ingest consumption (F-02):**
   - In the ADR-0056 **merge** branches (`pipeline.rs:848-886` and `pipeline.rs:1139-1179`):
     - Increment `effects.tracks_reused = effects.tracks_reused.saturating_add(1)`.
     - Set `any_membership = true; any_reuse = true;`.
     - For the byte-identical merge branch (`848-886`), also increment `effects.assets_reused = effects.assets_reused.saturating_add(1)` and call `crate::metrics::WORK.record_exact_reuse()`.
   - In the ADR-0056 **replace** branch (`pipeline.rs:1051-1113`):
     - Increment `effects.tracks_reused = effects.tracks_reused.saturating_add(1)` (existing canonical Track reused with upgraded asset).
     - Increment `effects.assets_created = effects.assets_created.saturating_add(1)` (when a new asset row was created, or `assets_reused` if it already existed).
     - Set `any_published = true; any_membership = true;`.
     - Populate `track: Some(incumbent_ref)` and `asset_id: Some(swapped_asset_id)` on the pushed `TrackReport`.
   - Verify how **whack** (`quarantine_variant_source`) interacts with `auto_ingest_release_is_complete`:
     - When `quarantine_variant_source` successfully moves a losing file out of `incoming/`, on the next scan `candidate.audio_files` decreases; if ALL files in a drop were whacked (0 audio files left), confirm whether auto-ingest cleans up the now-empty drop directory or leaves an empty directory behind, and document/test that behavior.
2. **Fence `swap_preferred_asset` and record post-swap quality & fingerprint (F-03):**
   - Add `attempt: Option<AttemptFence>` to `ingest_store::swap_preferred_asset` and return `Result<(MediaAssetId, bool), StoreError>` (the asset ID and whether it was newly created).
   - Verify `owns_attempt` at the start and `verify_attempt_in_tx(&mut transaction, fence.job, fence.owner_epoch)` immediately before `transaction.commit().await?`, matching `commit_track`.
   - After `swap_preferred_asset` succeeds in `pipeline.rs`:
     - Fetch `incumbent_ref = ingest_store::track_ref(pool, incumbent).await?`.
     - Call `crate::store::quality::record(...)` with `incumbent_ref.public_id`, `swapped_asset_id`, `metadata_assessment`, `audio_assessment`, `combined`, `&quality_policy`, `now`, `attempt_fence`.
     - Call `record_fingerprint_evidence(...)` for `swapped_asset_id`.
     - Call `mark(pool, input, Milestone::Published, now, fence).await?` when `post_commit_owned`.
3. **Handle `quarantine_variant_source` errors truthfully (F-04):**
   - Change `quarantine_variant_source` to return `Result<PathBuf, std::io::Error>` (or `bool` + structured tracing warning).
   - If moving the file fails (e.g., permission error or cross-device `EXDEV`), log `tracing::warn!` with the exact error and path, include the failure in the audit detail (or fall back to copy+remove only if safe, or do **not** claim the file was quarantined if it is still in `incoming/`). Never silently swallow `rename` errors.
4. **Eliminate the `next_addition_position` concurrency race (F-05):**
   - Add a store helper `ensure_addition_membership(pool, release_id, disc, track_id, attempt)` (or lock the release row `SELECT id FROM release WHERE id = $1 FOR UPDATE` / advisory lock `(RELEASE_ADDITION_LOCK_CLASS, release_id)` inside the transaction that computes `COALESCE(MAX(position), 0) + 1` and inserts into `release_membership`).
   - For the "genuinely new song appended as addition" path (`pipeline.rs:1180-1184`), support an `append_as_addition: bool` mode in `MembershipInput` (or inside `commit_track`) so `MAX(position) + 1` is computed **inside** `commit_track`'s transaction under the lock rather than before `prepare_and_publish_task_verified`.
5. **Tests (required):**
   - Integration test in `api/tests/ingest.rs`:
     - ADR-0056 `replace` upgrades preferred asset, records MQS quality row for the new asset, increments `tracks_reused` and `assets_created`, and refuses commit when `AttemptFence` is stale.
     - ADR-0056 `merge` increments `tracks_reused` and `memberships_added`.
     - Concurrent additions on the same `(release, disc)` do not fail with `MembershipPositionTaken`.
   - Auto-ingest test: watched drop directory whose tracks resolve via ADR-0056 `merge` / `replace` is consumed cleanly to `.consumed/`.

---

### Phase DR-03 — Restore ADR-0018 exact-byte reuse fast path (F-06)

**Target files:**
- `api/src/ingest/pipeline.rs` (`lines 786-888`)
- `api/tests/ingest.rs`

**Exact requirements:**
1. In `api/src/ingest/pipeline.rs`, inside the `match compatible.as_slice()` → `[owner]` arm (after handling `slot_occupant.filter(|occ| *occ != owner.track)`):
   - When `slot_occupant` is `None` or `Some(owner.track)`:
     - Short-circuit directly to `ingest_store::ensure_membership(pool, &membership, owner.track, attempt_fence)`!
     - Do **not** fall through to `prepare_and_publish_task_verified`, `commit_track`, `quality::record`, or `record_fingerprint_evidence`.
     - Increment `effects.tracks_reused += 1`, `effects.assets_reused += 1`, and if `added` then `effects.memberships_added += 1`.
     - Call `crate::metrics::WORK.record_exact_reuse()`.
     - Set `any_membership = true; any_reuse = true;`.
     - Finish `resolve_timer` with `StageOutcome::Succeeded`.
     - Push `TrackReport` with `action: TrackAction::Reused`, `track: Some(owner_ref)`, `asset_id: Some(owner.asset)`, `digest: Some(source_digest)`, `reason: None`.
     - `continue;` to next track.
2. Verify all existing exact-byte reuse tests in `api/tests/ingest.rs` (including `equivalent_reimports_reuse_each_unique_semantic_owner_after_shared_bytes` and `reversed_shared_byte_ingestion_order_reuses_each_unique_owner`) pass and additionally assert `TrackAction::Reused` and that no redundant `fpcalc` / publication occurred.

---

### Phase DR-04 — Fix retro-fold ops script defects (F-07)

**Target files:**
- `scripts/ops/fold-duplicate-releases.sh`

**Exact requirements:**
1. Fix `row_number()` partitioning in both Phase 1 (`line 261`) and Phase 2 (`line 377`):
   ```sql
   + row_number() OVER (PARTITION BY u.disc_number ORDER BY u.position) AS new_pos
   ```
2. Address stranded `replace_candidates`:
   - When a matched track on the losing release (`tl`) has a strictly higher `melodee_asset_quality_score` (using the lineage-aware score from DR-01) than the canonical release's track (`tc`):
     - Either **swap `preferred_asset_id`** safely in-transaction (only if the asset is `available` and its `media_asset.track_id` ownership invariant is preserved — note `PREFERRED_ASSET_SAME_TRACK` constraint requires either re-parenting the `media_asset` row to `tc.id` on conflict-free digest or copying the asset reference cleanly; check `api/migrations/0001_catalog_identity.sql` and `api/src/store/correction.rs` for how Track merges transfer assets!), **OR** if asset transfer is intentionally left to the API correction/merge service, emit a machine-readable action list of `(canonical_track_public_id, loser_track_public_id, loser_asset_public_id)` in `fold_plan` and audit detail so operators can execute it via the API rather than losing visibility after retirement.
   - Inspect `api/src/store/correction.rs` before choosing, and verify `shellcheck scripts/ops/fold-duplicate-releases.sh` passes cleanly.

---

## 5. Track B — ADR-gated architectural improvements (DR-05 to DR-06)

> **STOP GATE:** Do **not** begin implementing DR-05 or DR-06 until the project
> owner has explicitly accepted the corresponding Proposed ADR(s) authored in
> DR-00, and the accepted ADR metadata + reciprocal `amended_by` links are
> updated and pass `python3 scripts/adr.py check`.

### Phase DR-05 — Same-slot quality upgrade (ADR-A) & non-MP3 source-digest reuse (ADR-B)

**Precondition:** Owner accepts Proposed ADR-A and/or Proposed ADR-B.

1. **Same-slot quality upgrade (ADR-A):**
   - In `api/src/ingest/pipeline.rs`, when `target` is `TrackTarget::Existing(existing_id)` and there is **no** slot conflict with a different Track (`slot_occupant.is_none() || slot_occupant == Some(existing_id)`):
     - Query `track_asset_quality(pool, existing_id.raw())`.
     - Compare `quality_of(&facts)` against `incumbent_quality(...)` (using DR-01's lineage-aware comparison).
     - If `incoming > incumbent_score`: publish via `prepare_and_publish_task_verified`, call fenced `swap_preferred_asset`, ensure membership if `slot_occupant.is_none()`, record MQS quality + fingerprint + audit entry, increment `tracks_reused` and `assets_created`.
     - If `incoming <= incumbent_score`: ensure membership if `slot_occupant.is_none()`, skip publication/transcoding, report `TrackAction::Reused` (increment `tracks_reused`, `assets_reused`), and keep the incumbent untouched.
   - Add integration tests covering:
     - Same-slot MP3 128k → FLAC upgrades `preferred_asset_id` and records new MQS + audit.
     - Same-slot FLAC → MP3 128k keeps incumbent and publishes no new asset.
     - Same-slot FLAC → different FLAC (same quality tier) keeps incumbent.
2. **Pre-normalization source digest tracking (ADR-B):**
   - Add forward migration `api/migrations/009X_media_asset_source_digest.sql`:
     - Create `media_asset_source_digest (id BIGSERIAL PRIMARY KEY, media_asset_id BIGINT NOT NULL REFERENCES media_asset(id) ON DELETE CASCADE, digest_algorithm TEXT NOT NULL, source_digest TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), UNIQUE (media_asset_id, digest_algorithm, source_digest))` with an index on `(digest_algorithm, source_digest)`.
     - Verify deletion cascade in `api/src/store/deletion.rs` works cleanly (ON DELETE CASCADE handles asset deletion automatically).
   - Record `(asset_id, "sha256", source_digest)` inside `commit_track` and `swap_preferred_asset` whenever `source_digest != asset.content_digest`.
   - Update `catalog::digest_owners` and `catalog::asset_facts_by_digest` to union/match both `media_asset.content_digest` and `media_asset_source_digest.source_digest`.
   - Add integration test in `api/tests/ingest.rs`: ingest a synthetic FLAC/WAV, then re-ingest the exact same FLAC/WAV on a second release (or same release) → verify `digest_owners` hits, FFmpeg normalization is skipped, `TrackAction::Reused` is returned, and `WORK.record_exact_reuse()` increments.

### Phase DR-06 — Track edition-suffix folding (ADR-C) & extended release edition folding (ADR-D)

**Precondition:** Owner accepts Proposed ADR-C and/or Proposed ADR-D.

1. **Track edition-suffix folding (ADR-C):**
   - Add forward migration `api/migrations/009X_track_edition_folding.sql`:
     - Create `IMMUTABLE PARALLEL SAFE STRICT` function `melodee_canonical_track_key(input text) RETURNS text` implementing the exact approved strip/preserve vocabulary from Accepted ADR-C.
     - Add stored generated column `canonical_title_key TEXT GENERATED ALWAYS AS (melodee_canonical_track_key(title_key)) STORED` to `track` with partial index `ON track (canonical_title_key) WHERE retired_at IS NULL`.
   - Update `catalog::track_candidates`, `catalog::digest_owners` compatibility check, and `ingest::commit_track`'s advisory lock scope + re-check to match on `canonical_title_key` + exact `primary_artist_ids` (preferring an exact `title_key` match if unambiguous).
   - Add comprehensive unit + database + ingest tests:
     - Positive folds: `"Vienna"` matches `"Vienna (2008 Remaster)"`, `"Vienna - Remastered"`, `"Vienna [2013 Remastered]"`, `"Vienna (Bonus Track)"`.
     - Negative guards (MUST NOT fold): `"Vienna"` vs `"Vienna (Live)"`, `"Vienna (Acoustic)"`, `"Vienna (Demo)"`, `"Vienna (Remix)"`, `"Vienna (Instrumental)"`, `"Vienna (Radio Edit)"`, `"Shine On You Crazy Diamond (Part 1)"` vs `"(Part 2)"`.
     - Verify `canonical_title_key` never appears in OpenAPI (`make contracts-check`).
2. **Extended release edition folding (ADR-D):**
   - Add forward migration updating `melodee_canonical_release_key(text)` (note: PostgreSQL generated columns referencing a function cannot simply `CREATE OR REPLACE` if the column depends on it without dropping/re-adding the generated column — test the migration on a populated disposable database!).
   - Update `catalog::resolve_or_create_release` per the owner's accepted decisions on Sub-decisions D1, D2, and D3.
   - Update `scripts/ops/fold-duplicate-releases.sh` and `scripts/ops/normalize-studio-titles.sh` if needed so they stay aligned with the updated function.
   - Add database tests in `api/tests/database.rs` covering `[Deluxe Edition]`, `- 2013 Remaster`, protected `Live`/`Acoustic` forms, and whichever reissue-year / creation-time normalization rules the owner accepted.

---

## 6. Phase DR-07 — Verification and quality gates

Run and record the literal command and output for every applicable gate. Do not suppress warnings, skip failing tests, or claim a gate passed if it did not run:

```sh
# 1. ADR governance and index validation (mandatory after any ADR change)
python3 scripts/adr.py check

# 2. Contract drift check (must remain unchanged / clean)
make contracts-check

# 3. API prechecks (runs unit + disposable-DB suites when initdb or MELODEE_TEST_DATABASE_URL is available)
make -C api prechecks

# 4. Targeted suites (explicitly verify new/modified tests ran)
cargo test --manifest-path api/Cargo.toml --test ingest
cargo test --manifest-path api/Cargo.toml --test database
cargo test --manifest-path api/Cargo.toml --test auto_ingest

# 5. Ops script lint (if modified)
shellcheck scripts/ops/fold-duplicate-releases.sh

# 6. Root quality gate (when ready for full validation)
make check
```

---

## 7. Required completion report format

When reporting back to the user (after Track A + DR-00, and again after Track B if approved), include:

1. **Architectural impact assessment:** affected components/boundaries, governing ADR IDs reviewed, new/amended ADR IDs created, and approval status (`Proposed` awaiting owner vs `Accepted` with owner reference).
2. **Phase status ledger:** updated copy of the Phase Map table with exact statuses (`VERIFIED`, `BLOCKED`, etc.).
3. **Completed scope & changed files:** clickable links to all created/modified files.
4. **Commands run & literal results:** exact test counts, pass/fail, and any coverage gaps (e.g., if disposable PostgreSQL was unavailable).
5. **Owner decisions required:** concise summary of the Proposed ADRs (especially ADR-A, ADR-B, ADR-C, and ADR-D's sub-decisions D1–D3) ready for a single owner reply.
6. **Remaining defects / deferred items:** explicitly note F-12 (acoustic fingerprint matching) as deferred unless requested.
