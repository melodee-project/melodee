# Status

## Unreleased — Artwork discovery and replacement (2026-12-20)

- Owner-directed implementation of the Artwork Manager (ADR-0100) is in
  progress on the assigned branch; no version bump, tag or publication has been
  made. The working contract carries additive artwork-search, provider-status,
  identity-evidence, lock, restore and exclusion operations: 267 paths / 328
  operations / 159 administrative operations / 444 schemas (artifact SHA-256
  `cc784d67120f2eefdbdb0a275005e82e099c2a57f395b50152042ff094c2f379`). This
  unreleased candidate extends the published v1.16.0 baseline; its additive diff
  is [candidate comparison](../api/design/evidence/implementation/openapi-diff-1.16.0-to-1.16.0-artwork.md).
- Delivered in source: migrations `0110_artwork_manager.sql`,
  `0111_artwork_identity_resolution.sql`, `0112_artwork_active_lookup.sql`,
  `0113_artwork_lookup_waiters.sql`, `0114_artwork_provider_throttle.sql`,
  `0115_artwork_provider_credentials.sql`, `0116_artwork_running_lookup.sql`,
  `0117_artwork_active_nightly.sql` and `0118_artwork_provider_attempts.sql`;
  purpose-aware local
  classification and ART-09 recovery in the real ingest handler; durable
  batch/target work with conditional publication, locks, exclusions and visual
  fingerprints; Cover Art Archive, fanart.tv, TheAudioDB and
  Wikidata/Wikimedia adapters; worker registration and a bounded local-time
  nightly schedule; Admin UI owner actions, revision restore, exclusion
  revocation, cross-page Release selection, all-missing work, independent
  multi-select Artist gallery replacement, transient review-only alternatives
  with server previews and explicit selection, a schedule control panel and
  bounded, expiring MusicBrainz/Wikidata no-ID identity resolution with
  independent corroboration, no accepted-ID writes and read-only evidence in the
  owner panel.
- Focused evidence: classifier/provider-config/conformance unit tests, redirect
  policy test, contract tests and the `artwork_manager` integration suite
  (conditional publication, ART-09 corrupt-audio recovery, CAA/Brave/MusicBrainz
  fixtures, nightly guard). These are fixture/targeted results, not
  live-provider, browser, scale, soak or release qualification.
- Round 4 independent review fixes: conservative local classification for
  ordinary release titles and ambiguous band/numbered names, system-Artist
  compilation cover recovery, conditional legacy cover imports, strict
  JPEG/PNG provider media types, composition-required quality upgrades, durable
  target retries, explicit manual negative-cache bypass, authoritative
  current-primary UI reads, ingest-triggered missing-artwork search dispatch
  with active-target coalescing, the shared job-resource enqueue fix, and a
  worker-only asynchronous review-alternatives flow, configurable
  local/remote per-purpose quality floors, and Release-root/cover-root bounded
  local recovery.
- Remaining qualification and implementation gaps are listed in
  `design/artwork-manager/WORKLOG.md`. Notably: no live provider credentials
  were used; source-provided MusicBrainz ids are proposed evidence only;
  scale proof G baseline comparison, cross-worker provider limits and the
  interleaved S13 scenario proof remain open, along with live-provider
  qualification and the final audit rerun.
  Local additional alternatives, Release Group edition guarding, ordered
  track-sequence corroboration, preferred-size ranking and per-worker-process
  per-provider concurrency are implemented.


## 1.16.0 — Sidecar discovery, Release aliases and File Inspector (2026-12-19)

- Source identity: product and API `1.16.0`; Admin UI `2026.12.10`; Auth UI
  `2026.12.2`; CLI `2026.12.10`. MINOR additive contract over the published
  1.15.0 baseline (ADR-0016, ADR-0097, ADR-0098, ADR-0099). Released as tag
  `v1.16.0` with a GitHub release; component images are published to GHCR and
  pinned by registry-confirmed multi-arch index digest.
- Released v1.16.0 baseline: SHA-256
  `a22bf649e500dc61e2d010eae4fb0c80bc4d04a8d686d3501de6f89c39144360`, 911,768 bytes,
  250 paths / 309 operations / 140 administrative operations / 409 schemas. The
  1.15.0 → 1.16.0 diff is additive: six added operations, fourteen added schemas,
  the required native-search `counts` object and the bounded Release detail alias
  collection
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.15.0-to-1.16.0.md)).
  The current unreleased artwork candidate extends this baseline to the candidate
  contract recorded in the Unreleased section.
- Additions: shared bounded sidecar metadata engine, added parsers and offline
  diagnostics (`melodee metadata ...`, ADR-0097); administrable Release aliases
  (migration `0109_release_alias.sql`, ADR-0098) and complete native-search
  totals; read-only Admin UI File Inspector backed by the bounded ingest parsers
  (ADR-0099); CLI Release alias and server-side sidecar inspection commands plus
  offline metadata diagnostics; legacy user-state duration reconciliation accepts
  longer native Tracks (ADR-0011, ADR-0041). Duplicate Artist aliases now return
  a conflict response.
- Qualification status is unchanged (`candidate`); production qualification
  remains a separate owner-authorized step.

## 1.15.0 — Public listener profiles, artwork and sorted catalog views (2026-12-18)

- Source identity: product and API `1.15.0`; Admin UI `2026.12.9`; Auth UI
  `2026.12.2`; CLI `2026.12.9`. MINOR additive contract over the published
  1.14.0 baseline (ADR-0016, ADR-0049-C04, ADR-0054, ADR-0095, ADR-0096). Released
  as tag `v1.15.0` with a GitHub release; component images are published to GHCR
  and pinned by registry-confirmed multi-arch index digest.
- Contract `1.15.0`, SHA-256
  `8845ba3baac4e8615f55b4a8cf24433c73d53b21eb9eaf2246f0d38ea1c949b9`, 886,753 bytes,
  246 paths / 303 operations / 134 administrative operations / 395 schemas. The
  1.14.0 → 1.15.0 diff is additive: six added operations, ten added schemas,
  optional `sort`/`direction` parameters and timestamp fields, `hasPrimaryArtwork`,
  the WebP upload request media type and public HTTPS artwork fetch
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.14.0-to-1.15.0.md)).
- Additions: opt-in public listener profiles at `/user/{profileKey}` and
  `/user/{verifiedEmail}` with self-service profile settings/avatar operations,
  edge routing, identifier log redaction and a public profile rate limit
  (ADR-0095, migration `0108_account_public_profile.sql`); WebP catalog artwork
  uploads with JPEG delivery derivatives (ADR-0049-C04); public HTTPS artwork URL
  fetching with retained host/credential/redirect/private-address/size controls
  (ADR-0096); server-sorted Release/Artist views, the Artist Overview Releases
  grid with missing-artwork filter, and the additive `hasPrimaryArtwork` field
  (ADR-0054). Editing stays in the API; no profile-editing form is added to the
  Admin UI.
- Qualification status is unchanged (`candidate`); production qualification
  remains a separate owner-authorized step.

## 1.14.0 — Robust inbound source processing (2026-12-18)

- Source identity: product and API `1.14.0`; Admin UI `2026.12.8`; Auth UI
  `2026.12.1`; CLI `2026.12.8`. MINOR additive contract over the published
  1.13.0 baseline (ADR-0016, ADR-0094). Released as tag `v1.14.0` with a GitHub
  release; component images are published to GHCR and pinned by
  registry-confirmed multi-arch index digest. Qualification status is unchanged
  (`candidate`).
- Contract `1.14.0`, SHA-256
  `e1c94b77e850eecb950237bd7ea58475fa6114b6926bc6be4901de0a3fd489a8`, 854,202 bytes,
  243 paths / 297 operations / 134 administrative operations / 385 schemas. The
  1.13.0 → 1.14.0 diff is additive: one added operation, two added schemas and
  two extended diagnostics schemas
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.13.0-to-1.14.0.md)).
- Additions: `POST /api/v1/admin/storage/inbound/actions` and inbound diagnostic
  fields (ADR-0094); Admin UI retry/ignore/metadata-override controls; CLI
  `admin storage inbound-action`; revisioned watcher state, reconciliation state
  refresh, review deduplication, modular metadata/inbound components and
  audiobook/residue reporting (migration 0107).
- Qualification status is unchanged (`candidate`); production qualification
  remains a separate owner-authorized step.

## 1.13.0 — Inbound review and ingest diagnostics (2026-12-16)

- Source identity: product and API `1.13.0`; Admin UI `2026.12.7`; Auth UI
  `2026.12.1`; CLI `2026.12.7`. MINOR additive contract over the published 1.12.0
  baseline (ADR-0016). Released as tag `v1.13.0` with a GitHub release; the
  owner authorized release, component image publication, lock digest update and
  production update on 2026-12-16
  ([approval](evidence/releases/1.13.0/approval.md)). Component images are
  published to GHCR and pinned by registry-confirmed multi-arch index digest;
  manifest status remains `candidate` (not qualified).
- Contract `1.13.0`, SHA-256
  `878a2aee90edaae99712b4a678e087bc590cd14649b8f0ebdb94dd78dbab0ae1`, 849,484 bytes,
  242 paths / 296 operations / 133 administrative operations / 383 schemas. The
  1.12.0 → 1.13.0 diff is additive: 1 added operation and 6 added schemas, nothing
  removed or redefined
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.12.0-to-1.13.0.md)).
- Additions: `GET /api/v1/admin/storage/inbound/reviews` (ADR-0093) providing
  path-scoped open-review counts/reasons, bounded review rows, exact watcher/ingest
  state and latest watcher scan diagnostics; Admin UI `/ingest/inbound` row
  badges/summary and a read-only diagnostics dialog with reason descriptions,
  review links and watcher state; CLI read-only `admin storage inbound-reviews`
  command with local bounds/path validation. Also includes ADR-0092 verified-tree
  release verification and the auto-ingest drop-root/review-reconciliation fixes.
- Scope limit: verified by component and disposable-database gates; production
  qualification remains a separate owner-authorized step.

## 1.12.0 — Automatic CUE/metadata ingestion and review reconciliation (2026-12-16)

- Source identity: product and API `1.12.0`; Admin UI `2026.12.6`; Auth UI
  `2026.12.1`; CLI `2026.12.6` (unchanged — only the mechanical contract
  re-vendor and release-metadata moves touch the components). MINOR release over
  the published 1.11.1 baseline (ADR-0016). Released as tag `v1.12.0` with a
  GitHub release. The owner authorized the release, component image publication,
  lock digest update and production update on 2026-12-16; the approval record is
  [design/evidence/releases/1.12.0/approval.md](evidence/releases/1.12.0/approval.md).
  Image publication and the production update follow the tag.
- Contract `1.12.0`, SHA-256
  `76cf84802120d6f33c807523c82bdf8dee860212b070397725aa5943ab821f37`, 838,425 bytes,
  241 paths / 295 operations / 132 administrative operations / 377 schemas. The
  1.11.1 → 1.12.0 diff is metadata-only: `functionalIdentical: true`, zero
  functional entries
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.11.1-to-1.12.0.md)).
- Additions: native-Rust single-file CUE + lossless image splitting and
  sidecar/filename/directory metadata completion (ADR-0090, superseding
  ADR-0088), bounded open-review reconciliation with close-on-success (ADR-0089,
  migration `0106`), automatic empty inbound-directory cleanup during ingestion
  scans (ADR-0091), and the post-1.11.1 `release-check` gate. Component versions
  are unchanged; only the contract re-vendor touches consumer artifacts.
- Scope limit: verified by the component gates and disposable-database suites in
  this repository; production qualification remains a separate owner-authorized
  step.

## 1.11.1 — Ingest review-queue corrections and release-metadata tooling (2026-12-14)

- Source identity: product and API `1.11.1`; Admin UI `2026.12.6`; Auth UI
  `2026.12.1`; CLI `2026.12.6` (all unchanged — only the mechanical contract
  re-vendor and release-metadata moves touch the components). PATCH contract
  over the published 1.11.0 baseline (ADR-0016). Released as tag `v1.11.1`
  with a GitHub release. The owner authorized the release, the component image
  publication, the lock digest update and the production update on 2026-12-14;
  the approval record is
  [design/evidence/releases/1.11.1/approval.md](evidence/releases/1.11.1/approval.md).
  Image publication and the production update follow the tag.
- Contract `1.11.1`, SHA-256
  `6cd47dad1f1615a1a29d0cc4e51066d26faca0806635b672ee815c08903b5afa`, 241 paths /
  295 operations / 132 administrative operations / 377 schemas. The 1.11.0 →
  1.11.1 diff is metadata-only: `functionalIdentical: true`, zero functional
  entries
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.11.0-to-1.11.1.md)).
- Corrections: automatic ingest no longer strands release directories that yield
  no usable audio (a review case is recorded instead), the stale-review reaper
  resolves inbound-relative review paths against the active volumes (ADR-0083
  C02/C05), and a release directory whose content changed after a terminal
  failed/cancelled watcher job is retried once stable (ADR-0051, ADR-0055).
  CI gains `cargo-fuzz` targets for the untrusted-input parsers, a gitleaks/CodeQL
  `analysis` workflow, hosted runs of all eleven database-backed API suites and a
  `release-metadata` gate check; the release metadata tool now records ordinary
  releases over the previous published contract (PROVENANCE schema `/3`).
- Scope limit: verified by the component gates and the disposable-database
  suites in this repository; production qualification remains a separate
  owner-authorized step.

## 1.11.0 — Release merge, featured-artist repair and storage detail (2026-12-14)

- Source identity: product and API `1.11.0`; Admin UI `2026.12.6`; Auth UI
  `2026.12.1`; CLI `2026.12.6`. MINOR additive contract over the published 1.10.0
  baseline (ADR-0016). Released as tag `v1.11.0` with a GitHub release; the
  component images were published to GHCR and the owner authorized the
  production deployment on 2026-12-14 (approval record:
  [design/evidence/releases/1.11.0/approval.md](evidence/releases/1.11.0/approval.md)).
- Contract `1.11.0`, SHA-256
  `5663a58a95b1010947c6a9bd164c2d4843ed68abf953b76beaee6d7ad0b11bfd`, 241 paths /
  295 operations / 132 administrative operations / 377 schemas. The 1.10.0 → 1.11.0
  diff is additive: 6 added operations, 15 added schemas, 3 changed schemas, nothing
  removed or redefined
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.10.0-to-1.11.0.md)).
- Additive surface (ADR-0086, ADR-0087): standalone administrative Release merge
  (preview, merge, history, migration `0105`), featured-artist extraction from Track
  titles with a Release-scoped repair action, and the storage volume detail
  operation. Admin UI gains reusable Artist/Release cards, Curation tabs, merge
  dialogs, profile avatars, a two-tab notification settings page and the summary-led
  System Status layout.
- Scope limit: verified by the component gates and the disposable-database suites in
  this repository; production qualification and the migration/repair on a real
  installation remain separate owner-authorized steps.

## 1.10.0 — additive client context, mix filters and self-service avatar (2026-12-14)

- Source identity: product and API `1.10.0`; Admin UI `2026.12.5`; Auth UI
  `2026.12.1`; CLI `2026.12.5`. MINOR additive contract over the published 1.9.0
  baseline (ADR-0016). The owner authorized the release and production deployment
  of the 1.10.0 images on 2026-12-14; the approval record is
  [design/evidence/releases/1.10.0/approval.md](evidence/releases/1.10.0/approval.md).
- Contract `1.10.0`, SHA-256
  `ca705e1af918d2ac043e58443881469fce0233322c38fb42e70a0f69b973868e`, 236 paths /
  289 operations / 126 administrative operations / 363 schemas. The 1.9.0 → 1.10.0
  diff is additive: 2 added operations, 5 changed schemas, nothing removed
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.9.0-to-1.10.0.md)).
- Additive surface (ADR-0082): Track display context on Track-bearing responses,
  `/tracks/random` mix filters, `GET /favorites/releases`,
  `GET /profile/avatar`, portable user-state references, track-artwork fallback to
  the containing Release cover, and capability flags.
- Scope limit: verified by the api_v1 secured suite (123 tests), the database suite
  (94 tests, including the ADR-0083 reaper), 265 lib tests and the CLI
  contract/catalog gates. Qualification of the wider catalog remains separate.

## 1.9.0 — source formats, catalog hygiene, drop janitor and ingestion fixes (2026-12-13)

- Source identity: product and API `1.9.0`; Admin UI `2026.12.4`; Auth UI
  `2026.12.1`; CLI `2026.12.4`. MINOR additive release over the published 1.8.0
  baseline (ADR-0016). The owner authorized the release and production deployment
  of the 1.9.0 images on 2026-12-13; the approval record is
  [design/evidence/releases/1.9.0/approval.md](evidence/releases/1.9.0/approval.md).
- Contract `1.9.0`, SHA-256
  `41b7668baab7f339999e9e4589806349c1ab93665ee6399100293373361a4e3c`, 798,784 bytes,
  234 paths / 287 operations / 126 administrative operations / 363 schemas. The
  contract change is **metadata only** — the 1.8.0 → 1.9.0 diff reports
  `functionalIdentical: true`, zero functional changes
  ([evidence](../api/design/evidence/implementation/openapi-diff-1.8.0-to-1.9.0.md)).
- Accepted source audio now covers `aac`, `aif`/`aifc`/`aiff`, `alac`, `ape`,
  `dff`, `dsf`, `flac`, `m4a`, `mka`, `mp3`, `oga`, `ogg`, `opus`, `wav`, `wma`
  and `wv`; all normalize to the stored MP3 320 kbps / 48 kHz profile
  (ADR-0076, ADR-0077). `.m4b` was removed again by ADR-0079 because it is the
  audiobook container.
- Ingestion outcomes changed: undecodable / unsupported / converter-failed and
  zero-byte sources are deleted with an `ingest.junk_source_removed` audit row
  instead of opening reviews (ADR-0078); audiobooks and radio plays — identified by
  spoken-word marker, genre tag or numbered chapter naming — are skipped without a
  review and without deleting the operator's files (ADR-0079); a canonical Track is
  placed in a Release at most once, so the duplicate decision runs for every
  duplicate rather than only on an occupied slot (ADR-0080).
- The drop janitor resolves the drop directory from the volume's automatic-ingest
  watcher instead of a hardcoded default, and `melodee admin drop-janitor` exposes
  the report (ADR-0081). Enforce mode remains off and owner-gated (ADR-0067).
- Scope limits: this is candidate software covered by component gates and
  disposable-database suites. It is not production qualification of the wider
  catalog, not independent acceptance and not evidence about owner-specific
  corpora.

## 1.8.0 — administrative surface, Track metadata editor, Artist merge, drop janitor and DSF ingest (2026-12-13)

- Source identity: branch `sph.2026-12-11.01`; product and API `1.8.0`; Admin UI
  `2026.12.3`; Auth UI `2026.12.1`; CLI `2026.12.3`; PostgreSQL `17`; nginx
  `1.29`. This is a MINOR additive release over the published 1.7.0 contract
  (ADR-0016); the owner directed the release and authorized production deployment
  of the 1.8.0 images on 2026-12-13. Component images are republished from the
  `v1.8.0` release tag.
- Release governance: [ADR-0075](ADR/0075-release-approval-evidence-and-complete-check-verification.md)
  (Accepted 2026-12-13, owner-directed) requires committed owner-approval
  evidence at `design/evidence/releases/<version>/approval.md` before any release
  mutation, and defines a release as green only when every workflow run for the
  release commit has concluded successfully. First applied in this release; the
  1.8.0 record is
  [design/evidence/releases/1.8.0/approval.md](evidence/releases/1.8.0/approval.md).
- Contract `1.8.0`, SHA-256
  `37c0a8dcec2cfc7dbd627d0360a29a86a63b3f08b0f269b79618ee9a0932bac7`,
  799,075 bytes, 234 paths / 287 operations / 126 administrative operations /
  363 schemas. Twelve additive administrative operations over 1.7.0 (Track
  metadata editor and verified tag write-back ADR-0069, Artist merge ADR-0074,
  review-queue bulk deletion ADR-0072, missing-artwork reports, System Doctor and
  redacted configuration projection ADR-0073, invitation re-issue ADR-0070), the
  report-only drop janitor (ADR-0067), DSF source ingest (ADR-0068) and
  embedded-tag year recognition. No operation was removed or redefined; the
  `resolve` operation's documented success status is corrected from 200 to 204 to
  match the wire behavior its handler has emitted since introduction.
- The required-response-field additions (`TrackMembershipRef`, `ReportCatalog`)
  are a recorded owner decision in
  `design/evidence/2026-12-13-contract-1.8.0-required-response-fields.md`;
  every consumer tolerates unknown response fields (Admin UI validator accepts
  extra properties; CLI API decoding is non-strict; Auth UI decodes as unknown).
- The 1.7.0 section below records the prior baseline; the published 1.7.0 release
  contract is tag `v1.7.0`, SHA-256
  `2bc46056b785dcd8d1a5656ce49aae52fe4d991deb065c5ea2a759a2235c635c`.

## 1.7.0 candidate — administration, diagnostics, presence and Artist merge (2026-12-12)

- Source identity: branch `sph.2026-12-11.01`; product and API `1.7.0`; Admin UI
  `2026.12.2`; Auth UI `2026.12.0`; CLI `2026.12.2`; PostgreSQL `17`; nginx
  `1.29`. `versions.lock.json` status is `candidate`: all six images are pinned
  by immutable digest and the four first-party images are published to GHCR.
  This is not a qualified release and makes no production-support claim.
- Contract `1.7.0`, SHA-256
  `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`,
  799,548 bytes, 234 paths / 287 operations / 126 administrative operations /
  363 schemas. Latest migration `0104_artist_merge_report.sql`; this round adds
  migrations `0101`–`0104`.
- **Administrative Artist merge (ADR-0074, Accepted; migration `0104`).** The
  Artist page merges one Artist into another in one transaction with an
  explicit mapping for every live source Release: map to a target Release or
  move it under the target. The target Release wins preserved fields;
  same-title/same-position Tracks are consolidated by preferred-audio quality
  with the loser retired, and a different title at an occupied position is
  appended as an addition after the highest occupied position on that disc.
  Credits, aliases, external IDs, artwork, listener state and relationships
  move with target precedence. The source Artist and absorbed Releases are
  hard-deleted without a redirect; the source name becomes a historical alias
  on the target, and a saved mapping report is available under Library →
  Artist merges. The direct-DB duplicate-Artist script remains a separate path
  that retires the loser and creates `artist_redirect`; the administrative
  merge does not.
- **Review queue cleanup (ADR-0072, Accepted; migrations `0101` and `0103`).**
  `GET /api/v1/admin/reviews` returns `reasonCounts` for the whole open queue and
  `openTotal`, independent of the current page or filter. Selected open cases
  (1–100) can be bulk-deleted; a linked canonical Track is deleted through the
  ADR-0048 cascade, and any Release that now fails the persisted-observation
  completeness check is reported as `releasesMarkedIncomplete`. Replaying a
  request is idempotent.
- **Missing-artwork reports (ADR-0054, ADR-0066).** Paginated, CSV-capable
  reports list Releases and Artists with no current `primary` artwork, using
  the same artwork role clients are served; rows with only additional gallery
  imagery are marked. The catalog report now also separates
  `unknownDurationTracks` (live Tracks whose preferred asset has no verified
  duration) from `tracksWithoutPreferredAsset`.
- **System Doctor and read-only Configuration (ADR-0073, Accepted; migration
  `0102`).** Admin UI → System → Doctor runs bounded read-only checks for
  version/contract, database and pool, migrations, clock skew, storage
  reachability, jobs, SMTP, provider circuits, compatibility credentials and
  configuration warnings. Admin UI → System → Configuration exposes effective
  non-secret values and only configured/absent status for secrets;
  configuration remains environment-only and `restartRequired` is true.
- **Default in-app security inbox (ADR-0073, Accepted; migration `0102`).**
  Administrators receive an in-app `warning` subscription by default at
  bootstrap, invitation and migration `0102` (a default, not a policy lock).
  Replay detection and recovery publish at `critical`; revocation, recovery,
  identity link/unlink, contact retirement and non-success outcomes publish at
  `warning`, as do capability/session changes. The header bell shows the unread
  count; routine successful sign-ins are not notified.
- **Now Playing presence (ADR-0071, Accepted).** Authenticated native stream
  activity, OpenSubsonic `submission=false` scrobbles (including common falsey
  spellings and form-encoded bodies) and Jellyfin start/progress requests
  refresh bounded presence. This is not a play fact and never writes a
  listening event; serving a native stream does not record a play, and a
  completed compatibility scrobble follows the normal listening-event path
  separately. Rows are per account/device and remain `playing` through the
  remaining verified duration plus a two-minute grace window. A Track without verified duration is shown
  for the grace window after its last observation rather than hidden.
- Scope limits: these are candidate features covered by component tests and
  disposable-database scenarios, not production installation, real-media merge,
  independent acceptance or production qualification. ADR-0071, ADR-0072, ADR-0073 and
  ADR-0074 were accepted by the project owner on 2026-12-12.

## Automatic cover detection for nested release directories (2026-12-11)

- Multi-disc releases no longer ingest without artwork: watcher-created
  ingest jobs now carry the candidate's ancestor directories within the drop
  (`coverRoots`, nearest first, drop root excluded), and automatic cover
  detection considers the conventional cover files among each cover root's
  **direct children** after the candidate's own tree (ADR
  [ADR-0065](ADR/0065-automatic-cover-detection-release-root.md)). The
  production observation behind the fix: every `Disc 01`/`Disc 02` job of the
  2026-12-11 multi-disc drops audited `ingest.cover … no verified cover
  found` while flat releases in the same drop attached `file:cover.jpg`.
- Direct-children-only selection is deliberate: a full-subtree scan of a
  shared ancestor could attach a sibling release's cover. Every cover-root
  candidate keeps the existing verification (symlink refusal, byte bound,
  decode, 300px floor) and attachment rules (only when the Release has no
  current artwork; best-effort; `ingest.cover` audit). Manual ingestion and
  flat candidates are unchanged.
- Covered by `cover.rs` unit tests (direct-child selection, sibling nesting
  refusal, source-tree precedence), a watcher cover-roots unit test, and the
  disposable-DB `watcher_consumes_a_multidisc_release_and_cleans_up_the_release_directory`
  scenario asserting the attached `auto_ingest` artwork and both cover audits.
- Releases already ingested without artwork are not retrofitted; the owner
  artwork upload path (or a re-ingest) remains the recovery.

## Artist artwork from numbered band photographs during auto-ingest (2026-12-11)

- Auto-ingest now attaches artist artwork and legacy gallery imagery (ADR
  [ADR-0066](ADR/0066-automatic-ingest-attaches-numbered-band-photographs-as-artist-artwork.md),
  activating the ADR-0054 role model): watcher-created ingest jobs attach the
  resolved release's main-artist artwork from a conventional `artist.jpg` or a
  numbered band photograph (`band.jpg`, `band01.jpg`, `Band 02.jpg`) in the
  candidate's own tree or the cover roots' direct children (ADR-0065 roots,
  nearest first). The first verifiable candidate becomes the Artist's
  `primary` artwork when the Artist has none — so it renders instead of the
  placeholder — and recognized conventional photographs are additionally
  imported as `additional` gallery imagery, bounded and deduplicated.
- Production observation behind the fix: the `Monstrosity (USA)` drop carries
  `Band 01.jpg`/`Band 02.jpg` at the discography root beside the album
  directories, while the artwork table held 14,313 Artist rows — every one
  `upload`, none `auto_ingest`: the artist-artwork and gallery attachment path
  was dormant (reachable only through an uncalled combined entry point) and
  numbered band photographs matched no known convention.
- Migration `0098_artwork_current_owner_primary_index.sql` narrows migration
  0020's role-agnostic `artwork_current_owner_idx` to `role = 'primary'`:
  single current primary per owner stays enforced while additional gallery
  imagery can accumulate (the stale index made every additional import fail
  once the owner held a current row).
- Outcomes are audited (`ingest.artist_artwork`, `ingest.artist_gallery`);
  attachment stays best-effort and never fails ingestion. Manual ingestion is
  unchanged. Covered by `cover.rs` unit tests (band-photo naming, candidate
  preference, direct-children boundary) and the disposable-DB
  `watcher_attaches_numbered_band_photos_as_artist_artwork` scenario (primary
  from the discography root, two gallery additions, both audits).
- ADR-0066 amends ADR-0065 (its C05 artist-scope clause); the amendment and
  its owner authorization are recorded in the ADR governance evidence.
  Artists ingested before this change are not retrofitted; the owner upload
  path remains the recovery.

## Automatic ingestion cleans up fully ingested release directories (2026-12-11)

- The watcher no longer leaves artwork-only residue in the drop: after a
  watched directory is fully ingested and consumed, ancestor release
  directories whose remaining subtree holds no audio or video are consumed
  with it through the same guarded rename-into-`.consumed`-then-delete
  mechanism, and the emptied chain is pruned up to the drop root (ADR
  [ADR-0064](ADR/0064-auto-ingest-cleans-up-ingested-release-directories.md)).
  This fixes the production multi-disc layout (`<release>/Disc 01`,
  `<release>/Disc 02`, `cover.jpg` at the release root), where each disc was
  ingested and consumed but the release root survived forever with its
  artwork and downloader metadata.
- Cleanup is bounded and fail-closed: it never blanket-deletes the drop (other
  inbound utilities keep their files), stops at the first ancestor that still
  holds audio or video, never follows symlinks, never consumes the drop root,
  and treats unreadable or over-bound subtrees as media-bearing. Video residue
  therefore keeps its directory, preserving the ADR-0050 video policy.
- The `ingest.auto.scan` audit entry and info log gain `ancestorsRemoved`,
  `ancestorsDeferred`, `pruneFailed` and `pruneReason`; a stopped cleanup logs
  at `warn`. `docs/operations.md` documents the fields.
- Covered by `api/src/job_handlers.rs` unit tests (media-free ancestor cleanup,
  video-residue stop, deep-chain prune, drop-root safety) and the disposable-DB
  end-to-end `watcher_consumes_a_multidisc_release_and_cleans_up_the_release_directory`.
- Residue directories created by the previous behaviour are not reached by the
  new code (nothing consumes them); the three observed in the production drop
  on 2026-12-11 need a one-time operator cleanup.

## 1.4.0 candidate — administrative deletion, account avatars, inbound video policy (2026-12-06)

- Contract `1.4.0` adds administrative Artist/Release/Track deletion with explicit
  `deleteReleases`/`deleteTracks` options (ADR-0048), account display-name editing
  and custom avatars backed by the artwork/storage pipeline (ADR-0049), and a
  liveness `startedAtMillis` field used for real uptime. Automatic ingestion now
  skips video-only drop folders and deletes videos from music-bearing folders
  under default-true `MELODEE_AUTO_INGEST_DELETE_VIDEOS` (ADR-0050).
- Admin UI: delete controls on Artist/Release/Track detail screens, account
  Profile/Avatar panels, real uptime on `/admin/` and `/admin/system/status`, the
  "Notifications" button label, and a clearly labelled Admin-UI-vs-API contract
  consistency panel.
- Automated evidence: API unit/contract tests and disposable-database deletion,
  cascade and avatar tests pass; `make contracts-check`, `make versions` and
  `make static` pass. The full API precheck verdict is recorded in the session
  handoff. This is a local candidate, not an independent acceptance, publication
  or production qualification; real-corpus deletion, shared-Track cascade and
  real-browser avatar qualification remain open.

## ADR governance migration to `design/ADR/` (2026-12-05)

- The owner instruction recorded in
  [design/evidence/adr-migration/OWNER-DECISION.md](evidence/adr-migration/OWNER-DECISION.md)
  made [design/ADR/README.md](ADR/README.md) and
  [design/ADR/0000-template.md](ADR/0000-template.md) the authoritative ADR
  policy and format. The migration completed:
  - the single flat, case-sensitive `design/ADR/` directory replaced the former
    `design/adr/` tree and its `api/`, `cli/` and `auth-ui/` subdirectories;
  - root records `ADR-0001`–`ADR-0005` were preserved, `ADR-0006` records the
    owner-directed flat-directory governance decision, and the former component
    records are `ADR-0007`–`ADR-0037` in one global sequence;
  - every record follows the mandatory template. Decision substance and historical
    statuses were preserved; recorded dates and approval provenance were preserved
    where present. Unknown legacy metadata, including unrecorded proposal and
    acceptance dates, was recorded as null and tracked, not fabricated;
  - the complete index is in [design/ADR/README.md](ADR/README.md). The
    old-to-new mapping is in
    [design/evidence/adr-migration/CROSSWALK.md](evidence/adr-migration/CROSSWALK.md),
    and `118` unverified legacy approval fields across `26` records are
    tracked in
    [design/evidence/adr-migration/legacy-exceptions.json](evidence/adr-migration/legacy-exceptions.json).
    Unresolved proposals remain `Proposed`.
  - root and component `AGENTS.md`, `api/design/DECISIONS.md`, active design and
    user documentation, the CLI gate script, the API manifest and all active
    links were repointed to the canonical records; obsolete ADR directories and
    competing governance instructions were removed.
- `scripts/adr.py` implements the local structural, schema, lifecycle,
  relationship, index and historical-baseline checks. It is invoked by the root
  quality gate; positive and negative tests are in `tests/test_adr.py`. The
  validator establishes structure and consistency, not semantic correctness or
  the authenticity of claimed approvals; owner and independent review remain
  required.
- Documentation/governance change only: no API behavior, contract, data or
  deployment change.

## Post-migration ADR review (2026-12-05)

- Under the owner instruction to review non-accepted ADRs and approve low/no-risk
  records, [ADR-0018](ADR/0018-ingestion-pipeline-as-built.md) and
  [ADR-0019](ADR/0019-mql-engine-as-built.md) were accepted as accurate as-built
  descriptions after verifying the cited source, tests and commits. Acceptance
  confirms the description only; it authorizes no new architecture.
- Under the owner's follow-up instruction, ADR-0020, ADR-0021, ADR-0022 and
  ADR-0023 were accepted on 2026-12-05. Their implementation conditions remain
  mandatory work; acceptance is not implementation or production qualification.
- ADR-0002 and ADR-0005 were revised per the review and then accepted on
  2026-12-05 after owner confirmation: ADR-0002 is narrowed to the minimum
  deployable boundary and ADR-0005 records API-first sequencing, a UI acceptance
  matrix, Playwright/accessibility/privacy gates and a feature-flag rollout
  condition.
- No active `Proposed` records remain; ADR-0001 is `Superseded` history.
- The full review and follow-up approvals are recorded in
  [design/evidence/adr-governance/POST-MIGRATION-APPROVALS.md](evidence/adr-governance/POST-MIGRATION-APPROVALS.md).
- No application behavior changed.

## Dynamic Playlist implementation (2026-12-05)

- [ADR-0005](ADR/0005-dynamic-playlist-management.md) and API
  ADRs [ADR-0020](ADR/0020-dynamic-playlist-definitions-and-authority.md),
  [ADR-0021](ADR/0021-bounded-dynamic-playlist-evaluations.md),
  [ADR-0022](ADR/0022-community-rating-membership.md) and
  [ADR-0023](ADR/0023-dynamic-playlist-interchange.md) are **Accepted** by the
  project owner on 2026-12-05; each record carries the owner instruction as its
  `decision_reference`.
- DP-01–DP-05 are implemented additively in the API: definition lifecycle and
  authority (migrations 0079–0082), `community.has_rating` and consent/privacy
  epoch, bounded materialized evaluation sessions, native/admin contract 1.2.0,
  and strict definition/snapshot interchange. The new required
  `dynamic_playlists` disposable-database suite and the HTTP contract test are
  registered in the API gate.
- The Admin UI provides the authorized Dynamic Playlists Library screens
  (catalog/mine/shared list, metadata detail + explicit preview, revision-bound
  editor, import review/apply, distinct definition/snapshot downloads, duplicate,
  lifecycle, artwork entry and current-account rating-sharing). The full Admin UI
  gate passes (209 unit tests, 41 fixture Playwright tests) and a separate
  API-backed disposable-stack browser spec creates, previews, activates,
  exports both documents, deactivates and retires a definition.
- The CLI implements definition create/edit/validate/preview/activate/
  deactivate/export/snapshot/import and current-account consent; `cli`
  prechecks pass (17/17) with 169 tests.
- OpenSubsonic/Jellyfin reuse the shared evaluator and bounded summary query;
  dynamic entry mutation is rejected explicitly. Protocol-specific acceptance
  tests and the DP-09 scale/HTTPS/device matrix remain pending.
- The baseline Auth UI contract-provenance disagreement and the CLI generated
  operation-count assertion were repaired without weakening contract authority.
- Remaining external qualification: real retained devices, the owner's corpus,
  production-scale DP-09 performance and owner-library import. No release,
  image, deployment, production migration or independent client repository was
  changed.

## ADR consolidation into `design/adr/` (2026-12-04) — superseded 2026-12-05

> Historical entry. Its routing (`design/adr/<component>/` and per-component
> indices) was replaced by the single flat `design/ADR/` policy on 2026-12-05.
> See the ADR governance migration entry above.

- Owner direction: the root `design/adr/` directory is now the single home
  for **all** ADRs. The component ADR directories moved here:
  `api/design/adr/` -> `design/adr/api/`, `cli/design/adr/` ->
  `design/adr/cli/`, `auth-ui/design/adr/` -> `design/adr/auth-ui/`.
  Distribution-level records remain at the top level of `design/adr/`.
- Record numbers and contents are unchanged; every inbound reference
  (component `AGENTS.md` files, root `AGENTS.md`, docs, design documents,
  changelogs, the CLI gate script and `api/MANIFEST.sha256`) was repointed.
  Historical evidence files, test fixtures and qualification snapshots keep
  their original wording and paths.
- The root `design/adr/README.md` is now the consolidated index; the
  component subdirectory READMEs remain the per-component indices. The root
  `AGENTS.md` routing rule now requires new component records to be created
  under `design/adr/<component>/`; component `design/` trees never hold ADRs.
- `admin-ui/` has no subdirectory; its decisions are recorded at the top level
  until a first component-specific record justifies `design/adr/admin-ui/`.
- Documentation-only change; no API behaviour, contract or migration impact.

## ADR governance and numbering (2026-12-04) — superseded 2026-12-05

> Historical entry. Its component routing and next-free-number-per-directory rule
> were replaced by the single flat `design/ADR/` global sequence on 2026-12-05.
> See the ADR governance migration entry above.

- The root `AGENTS.md` now defines when an ADR is required, where it is
  recorded (root `design/adr/` for distribution-level decisions, the owning
  component's `design/adr/` for component-internal ones), the numbering rule
  and the `Proposed`/`Accepted`/`Superseded` status vocabulary. All four
  component `AGENTS.md` files require reading the governing ADR indices before
  implementing and naming them in the work report.
- Added the missing root [design/ADR/README.md](ADR/README.md) index; it records that
  ADR-0002 (same-origin edge and storage layout) is the only open proposed
  record and needs an explicit owner decision, and clarifies that ADR-0004's
  2026-08-10 acceptance date predates the 2026-12-01 consolidation.
- Fixed the `api/design/adr/` numbering collision: the session-refresh record
  was a duplicate "ADR 0008" and is now
  [ADR-0017](ADR/0017-session-refresh.md), indexed in the API
  ADR README; `IMPLEMENTATION-STATUS.md` cites the new number. Historical
  evidence files keep their original wording.
- Added the as-built (reconstructed) record convention and the
  amend-on-contact obligation to the root `AGENTS.md`, with the matching rule
  in the root ADR index.
- First as-built records filed for the highest-drift-risk areas:
  [ADR-0018](ADR/0018-ingestion-pipeline-as-built.md)
  (ingestion) and
  [ADR-0019](ADR/0019-mql-engine-as-built.md) (MQL). Both
  were filed as evidence-cited reconstructions pending owner review and were
  accepted on 2026-12-05; both note that `src/mql/` has no pre-baseline history
  in this repository.
- Documentation-only change; no API behaviour, contract or migration impact.

## Troubleshooting logging (2026-12-04)

- Requests carry a validated or minted `x-request-id` and a `http_request` span;
  handler warnings/errors inherit `request_id` alongside the access line.
- The job runner logs claim/finish lifecycle with `job`, `kind`, `attempt`,
  `state`, `reason`, `terminal_failure` and `elapsed_ms`; terminal failures are
  `error`, retries/cancellation are `warn`, and lease loss names the job.
- Ingest logs release summaries (`source/tracks/reviews/terminal`) and failure
  reasons (including missing required fields); auto-ingest logs scan activity
  and `consumeReason`. Idle auto-ingest scans do not log.
- Operational guidance lives in `docs/operations.md`, `api/docs/deployment.md`
  and `api/docs/development.md`; durable state remains in jobs, attempts,
  ingestion reporting and `operations_audit`.

## Automatic ingestion consumes completed drops (2026-12-04)

- The watcher now clears its drop tree after ingestion: once an ingest job has
  committed one Track for every audio file discovered beneath a watched
  directory, the next scan moves the directory out of the drop (into the hidden
  `incoming/.consumed/` area) and deletes it. Review, rejection and partial
  publication runs keep their source for the operator. Manual ingestion is
  unchanged and still leaves its selected source in place.
- The consumed path's scan-state row is forgotten, so a later re-drop is
  discovered again rather than skipped as unchanged.
- Consuming needs write access to the copied directory tree; a tree the
  service user cannot write is kept in the drop and reported
  (`consumeReason=job.source.permission`), never partially deleted. The dev
  launcher repairs its disposable drop tree on startup, and empty parent
  directories left by a consumed nested release are pruned.
- Design updated in ADR [ADR-0004](ADR/0004-automatic-ingest.md) and
  `docs/operations.md`; covered by `api/src/job_handlers.rs` unit tests,
  `api/tests/auto_ingest.rs` and the end-to-end
  `watcher_consumes_a_fully_ingested_drop_directory` ingest test.

## Automatic ingestion on `main` (2026-08-10)

- Branch `main` carries the automatic-ingestion feature (ADR
  [ADR-0004](ADR/0004-automatic-ingest.md)): new `auto_ingest` job kind, watcher
  self-seeding, `auto_ingest_album_state` (migration 0076), zero contract
  change — OpenAPI remains 1.1.0 with byte-identical vendored copies.
- Migrations: 69 forward files, applied max version 76.
- Verified: API gate (`clippy -D warnings`, unit tests, `cargo test --workspace`),
  `bash scripts/dev-db.sh run` suite including `tests/auto_ingest.rs`, and the
  live dev stack: 15-folder drop → 15 ingest jobs, next scan
  `candidates=15 enqueued=0`, single-folder drop → exactly one enqueue,
  duplicate content never duplicated the catalog; `dev verify` now contains an
  automatic-ingestion stage.
- Version files intentionally unchanged (1.1.0); release bump belongs to the
  documented release process.

# Status — owner-testing remediation (branch `work/audit-remediation-102`)

> **Historical section (2026-12-03).** Everything below through the
> "Still not qualified" section records a past local candidate. At that time the
> distribution lock was `starter` with null image pins and the product/API were
> `1.0.0`/`1.1.0`. It is **not** the current source identity; the current
> baseline is the 2026-12-12 section at the top of this file.

**Outcome at capture: a committed, locally verified remediation candidate. This
was not an independent acceptance, a merge, a publication or a production
qualification.** The distribution lock was `starter`; every image pin in
`versions.lock.json` was `null`. Branch integration readiness and the external
qualification still open at capture are recorded in the private execution
evidence (`REMEDIATION-RESULTS.md`, `FINAL-CANDIDATE.md`, `REMAINING-WORK.md`).

## Historical source identity (2026-12-03)

- Branch: `work/audit-remediation-102` (not merged, not pushed).
- Consolidated baseline: `main` = tag `v1.0.0` =
  `6aec18c46a412a7ece6017c5ca7de8226b779757` (unchanged by this round).
- Previous round started at `add7e2fc44a162947bd3c52f06ebf877f6dfef90`;
  remediation-103 started at `86e97fd1dcdf4243bd6b85e5c41aaa6982a4d7fc`.
- Final application source commit for the evidence in this round:
  `84690a1154720a4cad191d92c74baaba72d834ab` (clean candidate build
  `q102-final103`).
- Product version `1.0.0`; API `1.1.0`; Admin UI/Auth UI `2026.11.0-rc.0`; CLI
  `2026.11.0-rc.1`.
- OpenAPI 3.1, version `1.1.0`, SHA-256
  `7ec27e49e48dc5babaff66cfb4d61e3a2675726fbde8a233b68afef28b3c3988`
  (176 paths / 201 operations / 247 schemas).
- Migrations: 68 forward files, applied max version 75.

## What this round corrected

- **CONTRACT:** one root regeneration entry point (`make contracts-generate`)
  regenerates every consumer; Admin UI validators and design evidence are current;
  `Search.nextCursors` and TrackDetail response guarantees are required again
  because the runtime always serializes them.
- **REAL STACK:** the four failing browser scenarios are fixed; the suite is a
  mandatory CI job; the three 500,000-Track scale scenarios execute and pass.
- **DATABASE:** independently generated bootstrap and application secrets;
  `melodee_app` is a restricted, non-owner runtime role; migrations and operator
  initialisation use the bootstrap credential in one-shot containers; an
  idempotent transition exists for existing installations.
- **GATES:** Ruff and ShellCheck are mandatory in the root gate; generated consumer
  drift fails without Node; advisory retrieval retries only transient failures.
- **SESSION:** stale rotations that complete after invalidation are not recorded;
  Admin and Auth share the byte-identical protocol; cross-tab sign-out is covered
  in a real browser.
- **AUTH UI:** the passkey suite's shared-account precondition is isolated and
  restored; the refusal assertion is scoped to the API alert; the full six-suite
  real-stack run is a mandatory CI job and passes twice consecutively.
- **WORKERS:** an idle-supervisor busy loop (24,040 transactions in three
  seconds, one pinned CPU core) is corrected and regression-tested.
- **STORAGE:** interrupted reclamation now finishes reference-aware cleanup, and
  a same-volume move retry no longer unlinks the object its new generation
  references. Regression tests cover both.
- **DATA:** exact-byte reimports are proven to hash/probe without decode,
  fingerprint or publication; ten composed failure windows and recoveries pass;
  composed export cancellation/disconnect accounting passes; the
  40,000/150,000/550,000 synthetic matrix executes; a 30-minute composed
  mixed-load endurance run executes. The earlier 550,000-Track mixed workload
  remains green.

## Verification executed on this candidate

| Check | Actual result |
|---|---|
| API full gate on disposable PostgreSQL | **PASS 35/35**, 0 failed, 0 skipped (101.9 s) |
| API `ingest` suite | **36 passed, 1 skipped** |
| API `database` suite | **87 passed, 1 skipped** |
| API `api_v1` suite | **92/92 passed** (one transient failure in a concurrently loaded run passed isolated and on a clean full rerun) |
| API `security` / `storage` / `media` / `jobs_flow` | 8/8, 20/20, 6/6, 5/5 |
| Admin UI full gate | **PASS** (all checks except the mock-API e2e run, which could not bind port 8080 because an unrelated user process owns it) |
| Admin UI real-stack browser suite | **17 passed, 0 failed** |
| Admin UI 500,000-Track scale suite | **3/3 passed** (500,002 tracks; first page 945 ms; 51 rows) |
| Auth UI full gate | **PASS** |
| Auth UI real-stack authentication suite | **6/6 passed twice consecutively** (44.8 s, 44.3 s) |
| CLI full gate | **PASS 17/17** |
| Contract and version consistency | **PASS** (`contracts.py check`, `versions.py check`) |
| Restricted `melodee_app` runtime | **PASS**: no SUPERUSER/CREATEDB/CREATEROLE/REPLICATION/BYPASSRLS; CREATE TABLE/ROLE/DATABASE denied |
| DATA-11 exact-byte activity | **PASS**: exact reimports hash/probe but do not decode, fingerprint or publish |
| DATA-17/DATA-08 composed failure windows | **PASS 10/10 windows and recoveries**; two cleanup defects corrected |
| DATA-25 composed export cancellation | **PASS**: 29.6 MB complete export, slow/abrupt clients, snapshot matched, recovery 3.4 s |
| DATA-27 40K/150K/550K matrix | **PASS**: no failures; DB 55.6/158.8/538.4 MB (listener), API RSS 32/78/148 MiB, PostgreSQL 143/242/364 MiB |
| DATA-28 30-minute composed endurance | **PASS**: 24,531 requests, 0 failures, 0 admission rejections; 29 per-minute samples; recovery 3.5 s |
| Owner-testing quickstart (fresh worktree) | **PASS 40/40**: browser bootstrap, ingestion, duplicate reimport, artwork, ranged streaming, CLI search, stop/start persistence |
| Root distribution gate | **PASS** (Compose interpolation, lint, contracts, versions) |
| Edge routing | **9/9 passed** in a disposable nginx 1.26.3/OpenSSL container |
| Contract regeneration | exit 0; second run produces no tracked changes |
| Composed first run (restricted role) | **40/40 checks** |
| Backup → destroy → restore into fresh installation | **PASS**, media/artwork byte-identical, listener state exact |
| Baseline-to-candidate upgrade / interrupted migration | **PASS** |
| 7,500-request / 550,000-Track mixed probe | **7,500/7,500 HTTP 200**, 0 failures, statistics match persisted state |
| Dependency advisories | API PASS, CLI PASS; no yanked crate remains |

These are local deterministic and disposable-stack results. They are not
independent acceptance, real-corpus or NAS qualification, live-provider
qualification, off-host recovery or sustained endurance evidence.

## Still not qualified (external or owner-controlled)

- Independent re-acceptance of this round's implementation evidence.
- Real owner-media performance and actual NAS/NFS behaviour. The 40K/150K/550K
  matrix is synthetic catalog measurement only.
- The 24-hour endurance requirement. A 30-minute composed mixed-load run with
  per-minute resource sampling is executed and recorded; it is not a substitute
  for 24 hours.
- Native ARM64 runtime, published immutable multi-architecture images and
  genuinely off-host recovery.
- Physical/synchronized WebAuthn and live Google credentials.
- Human assistive-technology acceptance.
- Explicit owner acceptance of any broader delegation policy than the recorded
  conservative SEC-03 policy.
- PROD-35 private vulnerability reporting if the repository setting remains
  disabled (no GitHub setting was changed).

**Do not describe this branch as merge-ready or release-ready without reading the
private final-candidate and remaining-work records.** Isolated small-collection
testing with synthetic fixtures and disposable copies is the supported milestone.

## Historical sections

The consolidation, 1.0.0 baseline, earlier candidate and development-era sections
below are retained as historical evidence. They describe earlier revisions and
must not be read as the current corrective candidate's status.

## Consolidation (2026-12-01)

The four component repositories (`melodee-api`, `melodee-admin-ui`,
`melodee-auth-ui`, `melodee-cli`) were consolidated into this repository under
`api/`, `admin-ui/`, `auth-ui/` and `cli/`, and the Git history was reset to a
single initial commit tagged `v1.0.0`. Component versions, wire behaviour and the
authoritative OpenAPI artifact are unchanged (`1.0.1`, SHA-256 `9241a9ab…`).
Development tooling, Compose build contexts, CI workflows and website imports now
use repository-local sources. The tag is an engineering baseline: it publishes
nothing and does not close any blocker below. The independent-review remediation
backlog (95 findings / 102 consolidated actions) remains open and is tracked
privately. The historical entries below describe the preceding, now superseded,
multi-repository layout; paths such as `../melodee-admin-ui/` in their evidence
references are repository-relative today.


## Implemented in this revision

- Lifecycle commands split from the qualification gate: `status`, `stop`, `smoke`
  and `db-backup` read only local configuration, so a broken lock, missing TLS
  material or unreadable storage cannot prevent diagnosis or shutdown.
- `install --resume` and label-based project detection. Existing containers,
  volumes or networks are never adopted silently; a database volume owned by a
  different Compose project produces an explicit warning instead of a silent
  empty install.
- Repeatable edge verification: `scripts/do-static-extras.py` checks Markdown
  links and renders both nginx templates through a real `nginx -t`, and
  `tests/test_edge_routing.py` runs the candidate edge against synthetic
  upstreams (route precedence, redirects, 404 catch-all, host rejection,
  forwarded client address, public-share rate limit).
- CI now lints (ruff and shellcheck), installs nginx, and runs the gate on Python
  3.11 and 3.13 with a required Compose render.
- Edge hardening: buffering is disabled only on streaming/SSE routes through a
  separate include; Auth UI security headers are vendored in this repository
  instead of being loaded from an unverified image path; the API's `/api/`
  request bound is the configured artwork maximum (`MELODEE_ARTWORK_MAX_BYTES`,
  default 50 MiB) while other routes keep 1 MiB; gzip for static assets;
  `init: true` on long-running services.
- `schema-check` no longer receives library/inbound media mounts or the front network; the API
  healthcheck accepts either `curl` or `wget` (still must be verified against
  the published image).
- New tests cover lock rejection, storage-path safety, provider-file allowlist,
  `.env`/Compose drift, install resume, label-based stop and the route table.
- The documentation website under `website/` was independently gated: npm audit
  0/0/0/0 with documented transitive overrides, clean `npm ci`, local/Pages-preview
  builds, link/anchor and Chromium browser checks. At that revision canonical
  cutover remained blocked by the then-unreviewed legacy archive; the next bullet
  records the reviewed archive and canonical local qualification. See
  `design/evidence/website/remediation.md`.

- Website publication preparation (independently executable scope): the reviewed
  static archive of `melodee-net` (`82f2d53…`, 126 files) now lives under
  `/legacy/`, with 128 reviewed URL decisions, 62 historical HTML redirects, 66
  copied assets/files, 7 documented exceptions and per-file provenance. Six
  component documentation sets (41 pages) are deterministically imported with
  exact revisions and source/output hashes; internal design/evidence is excluded.
  The pinned API OpenAPI artifact (`melodee-api` `0267c458…`, SHA-256
  `9241a9ab…`) renders a 183-operation static reference. Official favicons and
  social metadata are verified. Local, project-preview and canonical builds,
  archive links, redirects and Chromium checks pass. Component compatibility is
  explicitly unqualified (API 1.0.1 vs CLI/Admin/Auth 1.0.0 declarations). The
  actual GitHub Actions website workflow (run 46673293925) passed all 18 checks
  and deployed the **noindex project preview** at
  `https://melodee-project.github.io/melodee/`; live read-only verification
  passed. No canonical/DNS/custom-domain change, component image or distribution
  release was made. Distribution prechecks run 46673293638 exposed an nginx test
  harness permission bug; the harness is fixed and validated as a non-root
  Ubuntu 24.04/nginx 1.24 user, but needs a new CI run. See
  `evidence/website/`.

- Local development installation (2026-12-01): a first-class dev topology
  (`compose.dev.yaml`, project `melodee-dev`) builds API, Admin UI, Auth UI and
  CLI from this repository's component directories behind a loopback-only HTTPS edge with a
  private CA, digest-pinned PostgreSQL/nginx/Mailpit and persistent volumes.
  `./scripts/dev` provides doctor/configure/build/up/status/logs/rebuild/
  stop/start/bootstrap/fixtures/verify/cli/reset, and `./scripts/dev verify`
  passes **39/39** end-to-end checks on real services (bootstrap, passkey, mail,
  admin, CLI, ingestion, catalog, search, artwork, range streaming, duplicates,
  restart persistence). Upstream defects were fixed in the authoritative
  repositories: API operator Storage Volume registration and an explicit
  Mailpit SMTP opt-in, CLI private-CA trust, Admin UI container packaging plus a
  production-bundle chunk-order crash and CSP-violating inline script, CLI
  container packaging, API 1.0.1 adoption in all three consumers, and
  post-sign-in continuation to `/admin/`. Evidence:
  `evidence/local-dev/qualification-2026-12-01.md`; guide:
  `docs/development-local.md`.

- Authentication entry corrected (2026-12-01): the Admin UI now has one
  application-level boundary above the entire layout. Anonymous visitors are
  replaced by the dedicated Auth UI with a validated same-origin `/admin/…`
  continuation; the shell, navigation and protected reads never render first.
  Authenticated non-administrators get a standalone Access Denied page; API
  failure gets a standalone retry page; pending installations go to setup. The
  Auth UI was rebranded with the official badge/palette, presents only enabled
  methods and preserves the intended destination through magic-link and passkey
  sign-in. A real-browser run against `melodee-dev` passed **100/100** checks:
  all 54 protected route patterns anonymously, no shell/protected read before
  authorization, magic-link and passkey return, revoked session redirect,
  logout/Back, API outage and retry, invalid continuations, non-admin denial,
  pending-setup handoff and light/dark captures. Evidence:
  `admin-ui/design/evidence/auth-boundary/`,
  `auth-ui/design/evidence/auth-boundary/` and
  `dev/evidence/auth-boundary-report.json`. This is local-installation
  qualification, not published-image or production qualification.

- Production cutover completed (2026-12-01): `https://melodee.org` and
  `https://www.melodee.org` now serve the Docusaurus website from this repository,
  deployed automatically from `main` (deployment `8203325509` at `4cceec8`).
  The organization verified `melodee.org`, the custom domain moved from
  `melodee-net` to `melodee`, the certificate is approved for both hostnames and
  HTTPS is enforced. The first attempt failed verification through edge lag and
  rolled back automatically; the hardened run (edge readiness wait, verification
  retry, legacy Pages healing, preview redeploy on rollback) passed 46/46
  canonical checks with 128/128 historical URLs and zero console errors.
  `melodee-net` keeps its Jekyll site, releases and packages but no longer owns
  the domain and no longer carries `docs/CNAME`. DNS was not modified. Repo
  homepage is `https://melodee.org`. Remaining: social preview upload, archive
  acceptance, component version reconciliation. See
  `evidence/website/cutover-completion-2026-12-01.md`.

## What the gates actually prove

The root gate proves source-level behavior: validation, Compose interpolation,
nginx configuration syntax, unit tests and routing between synthetic upstreams.
It does **not** prove that any published image has the expected entrypoint,
ports, assets, health tooling, UID/GID, migration behavior or security headers.
The disposable qualification above does prove local first-run, restore,
migration and browser behaviour on source-snapshot images, but neither proves a
published release or multi-architecture support.

## What can be done without published images

Static validation, edge routing, lock/pin validation, lifecycle tooling, tests,
documentation and contract bookkeeping. Do not invent component image references,
digests, ports or runtime contracts to make a gate pass. D1 publication and the
real-stack half of D2 remain external blockers.

## Baseline verification — pre-existing failures (not migration-induced)

These failures reproduce identically on the pre-consolidation component sources at
the captured HEAD. They are recorded, not fixed, and no finding in the private
independent-review backlog is closed by this baseline.

| Check | Result | Evidence |
| --- | --- | --- |
| API `cargo fmt --all -- --check` | FAIL: `api/src/storage_cli.rs:278` formatting diff | Same diff in the pre-consolidation `melodee-api` working tree at `df1ff9a`. |
| API clippy (`-D warnings`) | RESOLVED (remediation branch) | The three baseline lints were fixed (Debug now includes every field without exposing the SMTP secret; storage CLI uses `clone_into` and a let-chain), and the full API gate now passes 35/35. |
| Website `npm run prechecks` | RESOLVED (2026-12-01): newly published advisories produced 1 critical and 19 high results through `webpack-dev-server` -> `sockjs` -> `websocket-driver` | Every high result was a transitive consequence of the one critical package. The reviewed `websocket-driver@0.8.3` override in `website/package.json` (documented in `website/DEPENDENCY-SECURITY.md`, regression test `website/scripts/websocket-driver.test.mjs`) restored a clean audit. No audit suppression, exclusion or forced upgrade; `@docusaurus/core` remains on its latest published `3.10.2`. |
| Website `npm run prechecks` | RESOLVED (2026-12-10): newly published `css-what` advisories produced 30 moderate results (3 unique advisories) | Every entry was transitive to `css-what@6.2.2` through `css-select`, `cheerio`, `svgo`, `cssnano`, `html-webpack-plugin` and the Docusaurus packages. The reviewed `css-what@8.1.0` override in `website/package.json` (documented in `website/DEPENDENCY-SECURITY.md`, regression test `website/scripts/css-what.test.mjs`) restored a clean audit without a Docusaurus major upgrade, suppression or forced fix. Evidence: `design/evidence/website/audit-2026-12-10.md`. |
| Edge routing tests | SKIP locally (NOT RUN) | `nginx` is not installed on the baseline host and `sudo` is unavailable; the tests and the nginx `-t` checks run in the distribution CI workflow. |

Everything else in the component gates passed: API unit/integration/contract/
storage/auth/jobs/media plus the disposable PostgreSQL, ingest, secured API,
security and soak suites; Admin UI format, lint (8 pre-existing warnings),
typecheck, unit and build; Auth UI format/lint/typecheck/contract/secrets/deps/
unit/build; CLI 17/17 checks; distribution unit and static checks.

## Open release blockers

| ID | Blocker | Acceptance |
| --- | --- | --- |
| D-01 | Component image publication/visibility, immutable pins and architecture | All six references verified; source labels, digests, licenses, platform inventory and healthcheck tool (`curl`/`wget`) recorded. |
| D-02 | Admin UI container contract | Actual image serves `/admin/` + assets, expected headers and version metadata on internal HTTP port. |
| D-03 | Auth UI adapter, browser origin and handoff | Real-browser local-installation handoff, magic link, passkey, non-admin denial, revoked session, logout/Back, API outage and continuation security verified 100/100. The vendored security-header include removes the image-path dependency; the published image's template/static behavior and external handoff remain unverified (D-01). |
| D-04 | CLI container credential model, trust and file I/O | Bundled CLI on both architectures; secure interactive store or explicitly approved supported model; scoped automation, TLS, import/export. |
| D-05 | Fresh Storage Volume registration and NAS identity | Documented supported initial registration/protected objects; wrong/missing mount fails closed; no raw SQL. |
| D-06 | Routing, resource limits and security | Full API/client route inventory (including `/emby/` and other client top-level routes); trusted-proxy/client-IP contract; exact upload bounds (edge caps: 1 MiB default, configured `MELODEE_ARTWORK_MAX_BYTES` default 50 MiB on `/api/`, with per-route API bounds authoritative); range/SSE, secrets/logs, browser headers, network isolation and independent security review. |
| D-07 | Cross-component contract/version compatibility | Runtime contract hashes and supported API versions reconciled; actual API 1.0.1 remediation changes qualified with all clients. |
| D-08 | Upgrade and recovery | Interrupted fresh install, previous-to-next migration and full isolated restore with coherent media/DB verified. `install --resume` exists but its interrupted-install semantics are unqualified. |
| D-09 | Real media/client and platform qualification | Synthetic then owner-approved library/NAS, providers/DecentDB, actual Android/AA and desktop/compatibility clients, resource/soak checks on target platforms. |
| D-10 | Legacy transition and product identity | Old links/GHCR packages preserved, website/migration messaging coordinated, approved logo assets with recorded provenance/license. Assets are committed; provenance/license are still open. |
| D-11 | Release distribution and automation | Versioned downloadable bundle, checksums, release pipeline and required evidence, explicit owner approval. |

No blocker is closed merely by adding a document, unit test, candidate template
or setting a lock status. The gate distinguishes static checks from unavailable
runtime tests. See
[`evidence/2026-12-01-hardening.md`](evidence/2026-12-01-hardening.md) and the
historical [`evidence/STARTER-VERIFICATION.md`](evidence/STARTER-VERIFICATION.md).

## CMA production deployment on LXC 119 (2026-12-06)

- The owner-approved greenfield plan (`SETUP-SERVER.md`, operator-local and
  intentionally untracked in this repository)
  executed phases 1–2 for `music.shildreth.com`: GHCR images published and
  digest-pinned (candidate lock), LXC 119 provisioned with permanent identity,
  external PostgreSQL `melodee_cma` on `pgsql.home.arpa`, reverse-proxy front
  edge behind Caddy (ADR-0046), schema migrated, storage volume registered and
  smoke checks passed through the public origin. The owner's bootstrap enrolment
  is pending.
- Product fixes landed in the same deployment cycle: ADR-0046 proxy-front edge
  mode (`9fe2d70`, `1f7c831`), the `compose()` check-keyword collision
  (`7f6f7b6`) and the external-mode database network that must not stay
  internal (`24f7a23`).
- Deployment deviations are recorded in SETUP-SERVER.md: `sslmode=disable`
  because the published API image is built without SQLx TLS support (defect
  below); NFS plus an unprivileged CT requires `2775` traversal on the storage
  tree and a pre-created nested inbound bind destination.
- **Open defect:** `docs/configuration.md` documents PostgreSQL TLS through the
  URL (`sslmode`, `sslrootcert`), but the published API image's SQLx build has
  no TLS feature, so any TLS-requiring `sslmode` fails at connect. The live
  deployment uses `sslmode=disable` on a trusted LAN. A proper fix is an API
  dependency change plus image republish, re-pin and impact assessment; not
  yet scheduled.
- The lock remains `candidate` until the owner qualifies the installation;
  deployment actions therefore run with `--candidate`.

### CMA deployment addendum (2026-12-06, later)

- ADR-0047 (Accepted, owner-directed): the inbound root is now the sibling of
  the volume mount (`/media/inbound` next to `/media/library`); the library
  root contains only managed storage. API 1.3.1 ships the change; the CMA
  deployment runs the 1.3.1 image.
- `MELODEE_API_UID`/`MELODEE_API_GID` parameterize the API container identity
  (default 999, the image user). The CMA deployment runs 1000:1000 so the API
  shares NAS ownership and can consume operator-written drop directories; the
  `api-data` volume and library object trees were adjusted to match.
- Live verification: five operator-completed releases dropped in
  `/incoming/complete` were enqueued, ingested and consumed (removed from the
  drop) with no operator action; catalog holds 64 tracks / 6 releases and the
  objects tree 414M.
