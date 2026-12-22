# Administrative API additions

> The current candidate native contract is **1.16.0** (267 paths / 328 operations
> / 159 administrative operations / 444 schemas; SHA-256
> `cc784d67120f2eefdbdb0a275005e82e099c2a57f395b50152042ff094c2f379`). The
> authoritative surface and provenance are
> [`openapi/v1/openapi.json`](../openapi/v1/openapi.json) and
> [`openapi/v1/PROVENANCE.json`](../openapi/v1/PROVENANCE.json); release
> qualification is separate. Version labels in the development-era headings below
> are historical. ADR-0071, ADR-0072 and ADR-0073 are **Accepted** (owner approved
> all ADRs on 2026-12-12).

## Jobs

`GET /api/v1/admin/jobs` requires `admin_jobs` and returns a reverse-creation
keyset page. Filters: `state`, `kind`, `fromMillis`, `toMillis`, `schedule`,
`volume`, `active`; `limit` is 1–100. Rows include state, priority, timestamps,
progress, attempts, retry/cancel eligibility, schedule and Storage Volume
association, failure class/reason and request correlation id. Processed/total item
counts are `null` when the schema has no such measurement.

## Storage Assets

`GET /api/v1/admin/storage/assets` requires `admin_storage`. The storage family
is **interactive-only**: automation credentials are rejected even with
`operations.read`/`operations.write`, because storage administration can move or
quarantine media. Filters include
volume, format, availability, integrity state, preferred, quarantined, locked,
track and creation range. Results expose safe relative paths, never mount paths.
`available` reflects database/location state; it is not a live filesystem probe.

## Sidecar File Inspector

`GET /api/v1/admin/ingest/sidecar-inspector` and `POST
/api/v1/admin/ingest/sidecar-inspector/parse` require `admin_storage`, are
interactive-only (automation credentials are rejected) and are read-only
(ADR-0099). The GET operation returns the supported sidecar formats,
extensions, byte limit and report display limits. The POST operation accepts one
multipart part named `file`; the validated basename selects the parser and the
file bytes are parsed in request memory. Exactly one file is accepted, up to the
existing 256 KiB sidecar limit.

The report contains decoded-file statistics, parser identity, an outcome
(`parsed`, `parsedWithWarnings` or `unparsed`), summary metrics, typed field and
table sections, bounded diagnostics with source locations, and explanatory notes.
CUE, NFO, M3U/M3U8, SFV, LOG, TXT and JSON use the same bounded parsers as inbound
discovery. The reserved `melodee-metadata.json` filename is reported as an
operator metadata override; other JSON files are ordinary JSON evidence. The
report describes what this file contributes, not the final result of merging it
with other release evidence.

Malformed content in a supported format returns `200` with an `unparsed` or
warning-bearing outcome and diagnostics. `400` reports invalid multipart framing
or a filename, `413` reports content above the limit, and `415` reports an
unsupported extension. The file and report are not stored, enqueued, logged as
content or applied to a Release, and responses use `Cache-Control: no-store`.
Parsing never opens a path, resolves a playlist reference, verifies an SFV
checksum or fetches a URL.

## Inbound browse

`GET /api/v1/admin/storage/inbound?volume=<uuid>&path=<relative>` requires
`admin_storage` and lists one bounded directory (max 200), with name, type, size
and modification time. Absolute paths, `..` and escaped symlink targets are
rejected; only relative names are returned. Hidden volume internals are skipped.

## Inbound review and ingest diagnostics

`GET /api/v1/admin/storage/inbound/reviews` requires **both** `admin_storage`
and `admin_catalog`. It is read-only and returns diagnostics for `volume` at an
optional relative `path` (absolute and traversal paths are rejected);
`limit` (1–200, default 100) bounds immediate directory entries and
`reviewLimit` (1–200, default 100) bounds review rows. Recorded review source
paths are normalized against the selected volume's inbound root using
component-boundary matching; absolute container paths are never returned and
unresolvable paths are ignored (ADR-0093).

The response reports:

- `volume`, `path`, `kind`: the selected volume and normalized path;
- `openReviewCount`, `directOpenReviewCount`, `reasonCounts`: matching open
  cases in this path or subtree, cases whose source path is exactly this path,
  and reason-code counts with the union of missing fields;
- `entries`: immediate children for a directory with `name`, `kind`,
  `openReviewCount`, `directOpenReviewCount`, `reasonCounts` and exact-path
  `ingestState` where recorded;
- `reviews` and `reviewsTruncated`: bounded matching open review rows with
  public id, originating operation id, generation, subject, normalized
  `sourcePath`, reason code, missing fields, state and creation time;
- `ingestState`: exact-path watcher/ingest state from
  `auto_ingest_album_state` (signatures, latest job id/state/failure class/reason
  code, timestamps, source policy revision, ignored actor/reason and stable-handled
  skip indicator);
- `latestScan`: latest watcher scan job/audit with drop directory, job state,
  stable-handled/ignored/excluded/residue counters,
  failure/reason and counts, including the ignored loose drop-root audio count
  (`rootAudioFilesIgnored`).

It provides no resolve/reject or other mutation; review decisions remain on the
review detail endpoints. Bounds and fields are listed in the published contract
schemas (`InboundReviewSummary`, `InboundReviewEntry`, `InboundReviewItem`,
`InboundIngestState`, `InboundLatestScan`).

## Inbound operator actions

`POST /api/v1/admin/storage/inbound/actions` requires **both** `admin_storage`
and `admin_catalog`. The body accepts `volume`, inbound-relative directory `path`,
`action` (`retry`, `ignore`, `unignore` or `metadata`), optional `reason` and
optional `metadata` object (for `metadata`). `retry` enqueues an ordinary ingest
job and refreshes watcher state/clears ignore; `ignore` durably skips the path at
emission without deleting media; `unignore` clears scan state; `metadata` writes
the bounded `melodee-metadata.json` override sidecar and retries. Invalid/
unsafe paths, missing volumes or watchers are rejected; every action is audited
and returns the normalized path, action, optional job id, content signature and
ignored flag (ADR-0094).

The operator sidecar remains authoritative only because the server writes and reads
it as the reserved correction file. It is never replaced by metadata discovery.
Legacy fields keep their existing priority; explicit v2 overrides use scoped
`release.<field>` or uniquely identified `track[...].<field>` targets. A numeric
track target that is repeated across files is ambiguous and is not applied to the
first match. A correction may fill an absent field but cannot invent a track,
redirect its file, create a CUE cut or grant a validation bypass. Generated v2
output, ordinary JSON sidecars and self-declared parser/provenance fields have no
override authority and are not recursively ingested. Unsupported or malformed
optional logs produce diagnostics without invalidating otherwise valid audio;
required unsafe CUE boundaries remain hard errors. The local CLI uses the same
parser and evidence model for diagnosis only and cannot initiate these actions.

## Review evidence

`GET /api/v1/admin/reviews/{id}` requires `admin_catalog`. It returns subject,
source path, operation provenance, missing fields, factual evidence, prior
decisions, available actions and whether candidate evidence is stored. Candidate
arrays contain bounded `catalog_text_match` results when the subject text matches
catalog entries; these are explicitly inferred text matches with null confidence,
not identity proof. When no match exists they are empty and
`candidateEvidenceAvailable=false`. Resolution remains
state-gated and a second resolution is 404.

### Review queue listing

`GET /api/v1/admin/reviews?limit=&cursor=` requires `admin_catalog`. It returns
an `items` page plus:

- `reasonCounts`: open cases by `reasonCode` across the whole open queue, not
  just the current page;
- `openTotal`: the total open case count across the whole queue;
- `nextCursor`: an opaque cursor, absent/null on the last page.

`limit` is 1–100 (default 25); `cursor` is opaque and must be passed back
verbatim. The queue-wide counts are served by the partial indexes added in
migration 0101.

### Bulk deletion (ADR-0072 — Accepted 2026-12-12)

`POST /api/v1/admin/reviews/bulk-delete` requires `admin_catalog` **and recent
interactive authentication**; automation credentials are rejected. The body is
`{"reviewIds": ["<review uuid>", …], "deleteTracks": true|false}`:

- `reviewIds` must contain 1–100 review public IDs; other lengths are
  `400 invalid_reviews`.
- `deleteTracks` defaults to `true`. When a selected open case is linked to a
  committed Track, the Track is deleted through the same explicit cascade as
  `DELETE /api/v1/admin/tracks/{track_id}`; its Release memberships are removed,
  and a Release with a persisted source observation that is now short is
  reported as incomplete. Set `deleteTracks=false` to remove only the queue
  cases.
- Each removed case is retained as `rejected` evidence with a
  `review.delete` operations-audit entry; the reason is recorded as
  `state=rejected reason=queue-delete`.
- Replaying ids that are already closed or unknown is idempotent and does not
  fail the batch.
- The response is `{"queueItemsRemoved", "tracksDeleted",
  "releasesMarkedIncomplete": ["<release uuid>", …]}`.

Migration 0103 added the nullable review-to-Track/Release evidence link. ADR-0072
is **Accepted** (2026-12-12).

## Reports

Both missing-artwork reports require `admin_reports`:

- `GET /api/v1/admin/reports/releases/missing-artwork`
- `GET /api/v1/admin/reports/artists/missing-artwork`

They accept `cursor` (an opaque public-id cursor), `limit` (1–1000, default 100)
and `format=json|csv`. JSON is `{"items": […], "count": n}` where `count` is the
**returned page count**, not a catalog-wide total. There is no `total`,
`nextCursor`, page-count or total-pages field; keep requesting pages with the
`public_id` of the last item on the page as `cursor` until a page is shorter than
`limit` or empty. CSV returns the same page and columns, with
`hasAdditionalArtwork` included. Missing artwork means no current **primary**
artwork; additional gallery imagery does not satisfy the report.

Catalog Release summaries returned by `GET /api/v1/releases`, search, favorite
Release listings and `GET /api/v1/artists/{artist_id}` include
`hasPrimaryArtwork`. It is true only when the Release has a non-retired
`primary` artwork row, matching the missing-artwork report rule above; retired
revisions and additional-only imagery do not satisfy it. The field is additive
(ADR-0016) and does not change the operation or schema counts.

The catalog report (`GET /api/v1/admin/reports/catalog`) additionally exposes
`tracksWithoutPreferredAsset`, so a zero `unknownDurationTracks` cannot hide
Tracks with no preferred asset.

`GET /api/v1/artists` and `GET /api/v1/releases` accept an optional `sort` and
`direction` (`asc` or `desc`). Artists sort by `artist` or `created`; Releases
sort by `mainArtist`, `release`, `originalYear`, `created` or `updated`. When
`sort` is present the response cursor is opaque and must be reused with the same
sort and direction; a legacy public-id cursor is upgraded under the requested
sort. Omitting `sort` preserves the historical insertion order and public-id
cursor. List responses include `createdAtMillis` and `updatedAtMillis`; the
fields are additive and optional in the schema (ADR-0016), so existing clients
that ignore unknown response fields continue to work.

## System (ADR-0073 — Accepted 2026-12-12)

Both routes are read-only and never mutate configuration, restart a service or
expose a secret, connection string, token, contact address or binary object.
They require the `admin_jobs` capability; an automation credential may call them
with `operations.read` (the account capability is still enforced).

- `GET /api/v1/admin/configuration` returns `generatedAtMillis`, `source`,
  `restartRequired` and grouped `sections`. Non-secret environment values are
  shown; secret entries report only whether the value is configured. A change
  requires a process restart.
- `GET /api/v1/admin/doctor` returns `generatedAtMillis`, `overall`
  (`ok`, `degraded`, `failed`) and ordered checks with `key`, `title`, `status`
  (`ok`, `warn`, `fail`, `not_configured`), `summary`, optional `detail`,
  `remediation` and `latencyMs`. Checks cover version/contract, database
  connectivity and pool, migration ledger, clock skew, storage reachability, job
  backlog, SMTP handshake, provider circuits, compatibility-credential readiness
  and configuration warnings. The live SMTP handshake depends on the deployment
  environment.

## Notifications

`GET /api/v1/admin/notifications` requires `admin_jobs` and lists bounded delivery
state. `POST /api/v1/admin/notifications/test` queues a test event for an
owner-authorized delivery check. See [telegram-notifications.md](telegram-notifications.md).


Inventory benchmark: [adm-inventory.md](../design/evidence/implementation/adm-inventory.md).

## Account administration (historical 1.8.0 heading; current in 1.7.0)

Capability `admin_accounts` and an interactive session are required for every
account operation, including reads. Mutations additionally require **recent
interactive authentication**. This family is **interactive-only**: automation
credentials are rejected even when they carry `operations.read`/`operations.write`,
because the responses and mutations expose or change account lifecycle and
credential state. No automation scope delegates the `admin_accounts` capability.

| Operation | Notes |
|---|---|
| `GET /api/v1/admin/accounts?q=&limit=&cursor=` | Keyset page; `limit` 1–100 (default 25), `q` ≤100 chars |
| `GET /api/v1/admin/accounts/{account_id}` | Lifecycle metadata only |
| `PUT /api/v1/admin/accounts/{account_id}` | Display-name edit; duplicate-name rule and audit; recent auth required |
| `PUT /api/v1/admin/accounts/{account_id}/status` | `{"status":"active"\|"disabled"}`; disabled revokes every session family and invalidates automation credentials; changing your own status is `409 cannot_change_own_status` |
| `PUT /api/v1/admin/accounts/{account_id}/capabilities/{capability}` | Idempotent grant; unknown capability is `400 invalid_capability` |
| `DELETE /api/v1/admin/accounts/{account_id}/capabilities/{capability}` | Revoke; removing the last `admin_accounts` grant is `409 last_account_administrator` |
| `DELETE /api/v1/admin/accounts/{account_id}/sessions` | Revoke all families, returns `{"revoked":n}` |
| `POST /api/v1/admin/accounts/{account_id}/invitations` | Re-issues a one-time enrollment invitation for an existing never-enrolled account (ADR-0070); interactive-only and audited |

Responses intentionally exclude contact addresses, token digests, protected
object paths and listener state. A disabled account cannot authenticate by
session, refresh, magic link, passkey, Google or automation credential.

## Artwork upload

`POST /api/v1/admin/artworks/{owner_kind}/{owner_id}` requires `admin_catalog`
and a writable Storage Volume. Artist, Release, Track and Playlist owners accept
`image/jpeg`, `image/png` or `image/webp` bytes (1 byte–the configured artwork
maximum; default 50 MiB); decoded dimensions are bounded to 12,000 px and
80,000,000 pixels. The original is stored through the Storage Volume boundary
with its declared media type and extension, while 100/250/500 px delivery
derivatives remain JPEG. Account avatar uploads and provider artwork fetches
remain JPEG/PNG only (ADR-0049-C04) and use the same configured source-image
maximum (ADR-0101).
`POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` accepts a public
HTTPS image URL by default; a non-empty `MELODEE_ARTWORK_PROVIDER_HOSTS` list
restricts it to those hosts (ADR-0096).

## Release aliases (ADR-0098)

`GET /api/v1/admin/releases/{release_id}/aliases` returns a public-id keyset page
of scoped alternate names; `POST` creates one and `PATCH`/`DELETE` on the alias
id update or remove it. All four operations require `admin_catalog` and mutations
are audited. Release detail includes a bounded alias view. Native search matches
aliases only in the explicit allowlisted scopes and counts each Release once.
Aliases never participate in ingestion, identity resolution, edition folding or
merge-preview equality. A Release merge transfers unique aliases and deletion
removes owned aliases.

## Artist relationships (ADR-0063)

Factual Artist-to-Artist relationships link independently retained canonical
Artists (`member_of`, `founder_of`, `leader_of`, `contributor_to`,
`collaborates_with`, `side_project_of`, `backing_band_of`, `successor_of`)
without collapsing identities, aliases, or credits.

- Listener read (`GET /api/v1/artists/{artist_id}/relationships`): authenticated
  catalog read; returns only `verified` relationships referencing non-retired
  Artists.
- Administrative routes require `admin_catalog` capability and
  `catalog.admin.read` (`GET`) or `catalog.admin.write` (`POST`, `PATCH`,
  `DELETE`). Every mutation records an `operations_audit` entry
  (`artist_relationship.created`, `.updated`, `.verified`, `.rejected`, or
  `.deleted`).

| Operation | Notes |
|---|---|
| `GET /api/v1/artists/{artist_id}/relationships` | Verified relationships only (both directions, with human-readable labels) |
| `GET /api/v1/admin/artists/{artist_id}/relationships` | All statuses (`unverified`, `verified`, `rejected`) plus `evidence[]` provenance |
| `POST /api/v1/admin/artists/{artist_id}/relationships` | Creates a relationship with required `evidenceSummary`; resolves Artist redirects; canonicalizes symmetric `collaborates_with` ordering; validates calendar dates |
| `PATCH /api/v1/admin/artist-relationships/{relationship_id}` | Updates partial dates/ended/notes or transitions `verificationStatus` |
| `DELETE /api/v1/admin/artist-relationships/{relationship_id}` | Removes the relationship link only; never modifies either Artist's releases, artwork, metadata, or listener state |

## Artist merge (ADR-0074)

An administrator may merge one Artist into another with an explicit mapping for
every live source Release. The operation is one-way and audited; the source
Artist and any Release mapped into a target Release are hard-deleted with no
redirect. Same-title/same-position Tracks are resolved by preferred-audio quality
(the loser is merged and retired), different-title position conflicts are appended
as additions, and target metadata/artwork win. All source-Artist credits, aliases,
external IDs, artwork, listener state and relationships move to the target with
target precedence.

| Operation | Notes |
|---|---|
| `POST /api/v1/admin/artists/{artist_id}/merge/preview` | Read-only preview; body `{"targetArtistId":"…"}`; returns both Release lists and title/year suggestions |
| `POST /api/v1/admin/artists/{artist_id}/merge` | Body `{targetArtistId, reason, mappings:[{sourceReleaseId,targetReleaseId|null}]}`; returns the saved report |
| `GET /api/v1/admin/artist-merges?limit=&cursor=` | Newest-first saved report metadata |
| `GET /api/v1/admin/artist-merges/{merge_id}` | Saved Release mapping and counts |

All four require `admin_catalog`, and all four currently require recent
interactive authentication: the preview is read-only but shares the merge path's
step-up because it is a POST. A system, retired, redirected or self Artist is
rejected.
The source Artist and absorbed Releases return `404` after a successful merge.
