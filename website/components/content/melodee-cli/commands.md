---
title: "Commands"
sidebar_label: "Commands"
slug: "/melodee-cli/commands/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-cli" data-source-path="cli">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/cli">melodee-project/melodee</a> under <code>cli/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.13</code>. License MIT. Status: source candidate 2026.12.13; container image published to GHCR with a pinned digest; native release archives remain unpublished and unsigned; complete gate and disposable live suite are the qualification authority; not production-qualified. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

Implemented against the pinned native API contract **1.17.0** (267 paths
/ 328 operations / 159 administrative operations). The recorded live verification
used the `v1.0.0` baseline; current-pin live re-qualification is pending. Run
`melodee --help` for the exact current surface. There are no placeholder commands
for unavailable contracts.

The CLI is an API client: it never opens PostgreSQL, reads a Storage Volume
directly, resolves canonical identity itself, evaluates MQL or invents a server
route. Administrative and listener-state commands use only published operations.

Tables abbreviate additional options with `...`; `melodee <command> --help` is the
authoritative flag list, including defaults and value bounds. Global flags listed
at the end apply to every command.

## Foundation and catalog

| Command | Behavior |
|---|---|
| `profile add NAME --url URL` | Add profile; no duplicate overwrite |
| `profile list` / `use NAME` / `show [NAME]` | Manage/select a non-secret profile |
| `status` / `server health` | Unauthenticated liveness only; `readiness_verified` stays false because the pinned 1.17.0 artifact publishes no readiness operation, and the CLI does not call unpublished routes |
| `server status` | Liveness + pinned-contract negotiation; authenticated capabilities when a token is present |
| `server capabilities` | Authenticated server capability discovery |
| `doctor` | Config/liveness; with a token or stored login, contract + capability + auth negotiation |
| `version` | CLI CalVer version, release channel, pinned/supported API contract |
| `capabilities` | Locally implemented and deferred capability inventory; no server request |
| `search QUERY [--type all\|artists\|releases\|tracks] [--limit N] [--cursor C]` | Global Artist/Release/Track search; `--cursor` requires an explicit type |
| `artist list [--limit N] [--cursor C]` | Bounded Artist page |
| `artist show ID [--limit N] [--cursor C]` | Artist detail with aliases and a bounded Release page |
| `release list [...]` / `release show ID` | Release page / Release with ordered memberships |
| `track list [...]` / `track show ID` | Track page / Track with preferred asset |
| `favorite list [...]` | Account-scoped favorite page |
| `favorite show TRACK_ID` / `add` / `remove` | Explicit, idempotent favorite fact |
| `artwork show ID --revision N --size 100\|250\|500 --out FILE [--if-none-match ETAG]` | Immutable public JPEG variant; streams to a private file; 304 leaves the file untouched |
| `completion SHELL` | Raw shell completion script |
| `concert validate FILE` | Local concert set-list structure only; no Track resolution |

## Authentication and credentials

| Command | Behavior |
|---|---|
| `auth login [--method device] [--scope S] [--client-id ID]` | Device grant; issues a scoped, 30-day **automation** credential. Prints the user code and server-supplied verification URI on stderr; the CLI never approves it |
| `auth login --method magic-link --email EMAIL [--link-token-file FILE]` | Requests a magic link and confirms the one-time token as a native client (stdin when no file); stores a rotating **interactive session** |
| `auth bootstrap --code-file FILE` | One-time installation bootstrap; stores the native session |
| `auth accept-invitation --invitation-token-file FILE` | Accept a one-time account invitation and store the rotating native session |
| `auth status [--verify]` | Credential type, account, scopes/deadlines and storage; `--verify` checks server capabilities |
| `auth refresh` | Rotates the stored interactive session once (not valid for automation credentials) |
| `auth logout [--local-only]` | Automation: self-revoke endpoint. Session: `POST /auth/logout`. Removes the local credential only after success; `--local-only` is explicit |
| `auth methods` | Enabled authentication methods and operator prerequisites |
| `auth sessions list` / `revoke ID --yes` / `revoke-others --yes` | Interactive session inventory and revocation |
| `auth identities list` / `unlink ID --yes` | Linked external identities |
| `auth passkeys list` / `revoke ID --yes` / `label ID --label TEXT` | Passkey metadata and revocation; registration/assertion ceremonies remain browser-owned |
| `auth automation list` / `issue --name NAME --purpose TEXT [--scope S] [--expires-in-days N] --out FILE --yes` / `revoke ID --yes` / `revoke-self` | Scoped automation credentials; one-time token only in a private file. `revoke-self` revokes the credential in use, for an automation session retiring itself |
| `auth compatibility list [--protocol]` / `create --protocol ... --label ... --out FILE --yes` / `revoke ID --yes` | One-time OpenSubsonic/Jellyfin secrets only in a private file |

The device grant is **not** a refreshable interactive session; the CLI never
refreshes it. The interactive magic-link/bootstrap path is separate and follows
the published `rotateAtMillis` contract with single-flight rotation and one
bounded retry after a `401`. Both credential families are stored in the Linux
user-scoped `systemd-creds` store; there is no plaintext fallback.

## MQL (server-owned)

| Command | Behavior |
|---|---|
| `mql fields` | Versioned `mql/1` field registry |
| `mql validate QUERY\|--file FILE [--fail-on-invalid]` | Server validation; structured diagnostics with UTF-8 byte offsets. Invalid is a normal `200` answer unless `--fail-on-invalid` requests exit 4 |
| `mql execute QUERY\|--file FILE [--limit] [--cursor]` | Server execution; bounded page and opaque cursor |
| `mql preview QUERY\|--file FILE [--limit] [--cursor]` | Read-only execution with a small default page; never stores anything |
| `mql inspect FILE` | Local historical wrapper/raw text inspection only; not a validator |

Local query checks are limited to transport bounds; authoritative validation
always comes from the server.

## Playlists

| Command | Behavior |
|---|---|
| `playlist list [--limit] [--cursor]` | Legacy all-playlist inventory with ordered occurrences |
| `playlist list --scope personal\|catalog [--view mine\|shared] [--q TEXT] [--state] [--visibility] [--order] [--list-sort]` | Dynamic definition metadata only; never evaluates |
| `playlist show ID [--limit] [--cursor]` | Definition metadata without evaluation for dynamic playlists; static/concert keep the historical detail response |
| `playlist show ID --scope personal\|catalog [--evaluate]` | Explicit metadata scope; `--evaluate` starts a server session for a dynamic definition |
| `playlist create --title ... --kind static\|dynamic\|concert [--mql] [--concert-*]` | Historical static/dynamic/concert create shape |
| `playlist create --kind dynamic --mql ... --order ORDER --max-tracks N [--active BOOL] [--scope personal\|catalog] [--idempotency-key KEY]` | Bounded dynamic definition create; personal native or catalog admin route |
| `playlist update ID --revision N [--title] [--description\|--clear-description] [--visibility] [--mql] [--concert-*]` | Historical personal/concert update shape |
| `playlist update ID --revision N --scope catalog [--title] [--description\|--clear-description] [--visibility] [--mql] [--order] [--max-tracks] [--active BOOL]` | Complete catalog definition edit merged from current metadata; `--active` uses the explicit state route |
| `playlist activate\|deactivate ID --revision N [--scope personal\|catalog]` | Explicit desired lifecycle state |
| `playlist delete ID --revision N --yes` | Retire the playlist; history is retained |
| `playlist add-entry ID --track TRACK --revision N [--position] [--section] [--note]` | Append or insert one occurrence (static/concert) |
| `playlist move-entry ID ENTRY --revision N --position P [...]` | Move an occurrence; update section/note |
| `playlist remove-entry ID ENTRY --revision N` | Remove one occurrence and close the gap |
| `playlist order ID --revision N --entry-id E ...` | Full reorder naming every occurrence once |
| `playlist preview ID [--revision N] [--mode explicit\|automatic] [--page-size 1..100] [--scope]` | Begin an explicit server evaluation of a saved definition; revision defaults to current metadata |
| `playlist preview --file FILE [--scope personal\|catalog] [--mode] [--page-size]` | Server-validated unsaved draft preview; the CLI never parses MQL |
| `playlist export ID [--revision N] [--out FILE]` | Historical `melodee-playlist/1` point-in-time export |
| `playlist export ID --format definition [--revision N] [--scope personal\|catalog] [--out FILE]` | `melodee-dynamic-playlist/1` definition document |
| `playlist snapshot ID --evaluation EVAL [--out FILE]` | Complete ordered `melodee-playlist-snapshot/1` for that session |
| `playlist snapshot ID [--revision N] [--mode] [--page-size] [--scope] [--out FILE]` | Explicitly builds one evaluation at the current revision, then exports its complete membership and reports mode/cap |
| `playlist import FILE --mode create\|append\|replace --idempotency-key KEY [--playlist ID --revision N] [--yes]` | Historical `melodee-playlist/1` or published import body; replay-safe and atomic |
| `playlist import FILE --format definition --scope personal\|catalog --mode create\|replace\|copy --preview [--playlist ID --revision N] [--source-namespace NS --source-instance INST]` | Server import plan with decision, differences, warnings, acknowledgements and `canApply`; legacy documents require an explicit source |
| `playlist import --format definition --scope personal\|catalog --plan PLAN --apply --idempotency-key KEY [--ack CODE ...]` | Applies a reviewed plan; apply rechecks authority, revision and acknowledgements |
| `playlist import FILE --format snapshot --mode create --preview [--idempotency-key KEY] [--out FILE]` | Adapts a snapshot into the user-state reconciliation preview as a create-only static playlist |
| `playlist import --format snapshot --mode create --plan PLAN --apply [--revision PLAN_REVISION]` | Applies the user-state plan; plan revision is read from the plan when omitted |
| `playlist validate FILE` | Local draft structure only |

Entry ids are stable **occurrence** ids, never Track ids. Deliberate repeated
Tracks are preserved and never deduplicated. A stale mutation is a server `409
revision_conflict`; the CLI does not retry it blindly.

The personal definition route does not accept a result-policy edit; upgrade or
replace a personal policy with `playlist import --format definition --mode
replace`. Definition and snapshot exports are written atomically to a private
`0600` file; progress and errors stay on stderr.

## Listener state, history and playback

| Command | Behavior |
|---|---|
| `listener state TRACK` | `{favorite, rating, disliked}` as independent facts |
| `listener rating set TRACK 1..5` / `clear TRACK` | Rating only; does not change favorite/dislike |
| `listener dislike set TRACK` / `clear TRACK` | Dislike affects automatic playback only |
| `listener preferences show` | Complete playback preferences |
| `listener preferences set --autoplay-enabled BOOL --prefer-lossless BOOL --scrobble-enabled BOOL [--exclude-genre ID ...]` | Complete replacement |
| `listener preferences exclude-genre ID ...` / `include-genre ID ...` | Targeted read-modify-write; preserves other facts |
| `listener genres` | Closed, versioned canonical genre registry |
| `listener community-sharing show` | Current account's community rating-sharing consent and revision |
| `listener community-sharing set true\|false --revision N` | Current-account consent with a revision guard; there is no targeting flag |
| `playback autoplay [--limit] [--seed]` | Deterministic bounded automatic-playback candidates and policy |
| `playback report --track TRACK --event-id ID --played-ms N --completion --occurred-at-millis` | Explicit play fact; qualification is server-owned and idempotent by event id |
| `history list [--from-millis] [--to-millis] [--limit] [--cursor]` | Qualified personal plays, newest first |
| `history recent [--limit]` | Distinct recently played Tracks with counts |
| `history stats [--from-millis] [--to-millis] [--timezone IANA] [--limit]` | Totals, local-day buckets and Track/Artist/Release charts |

## User-state portability

| Command | Behavior |
|---|---|
| `state export [--out FILE]` | Exact `melodee-user-state/1` export; the server digest is preserved |
| `state inspect FILE` | Local schema/bounds validation and canonical SHA-256 verification; digest mismatch exits 4 |
| `state preview FILE [--mapping LEGACY=TRACK ...] [--target-account ID] [--idempotency-key KEY] [--out FILE]` | Non-mutating two-phase preview with conflicts and unresolved references |
| `state plans [--limit]` / `state plan ID [--limit] [--cursor]` | Plan inventory and decision detail |
| `state apply ID --revision N [--limit 1..1000] --yes` | Revision-bound batch; repeat until `status: applied` |
| `state apply-job ID --yes` | Durable import job; progress via `admin jobs watch`, cancellation via `admin jobs cancel` where the account holds `admin_jobs` |
| `state unresolved [--include-resolved]` / `state resolve ID --track TRACK` | Review and resolve legacy references |
| `legacy inspect FILE` / `legacy verify FILE` | C2B schema-1 archive structure/verification, read-only and local |

Preview never writes listener state. Apply requires the current `planRevision`
and explicit `--yes`. Import is conservative: favorites/dislikes are added if
absent, ratings are replaced only when strictly newer, existing summaries or
preferences become conflicts, and playlists are create-only. The CLI never
applies the owner's real archive.

## Sharing and notifications

| Command | Behavior |
|---|---|
| `share list [--limit]` | Owner share inventory; tokens are never listed |
| `share create --target-kind playlist\|release\|track --target-id ID [--expires-in-days] [--max-uses] --out FILE --yes` | Creates a bounded revocable share; one-time token only in the private file. Dynamic playlists are refused by the API |
| `share revoke ID --yes` | Immediate revocation |
| `share view --token-file FILE [--limit] [--cursor]` | Unauthenticated recipient view |
| `share stream --token-file FILE --track TRACK --out FILE` | Unauthenticated shared Track stream |
| `notification list [--limit] [--unread-only]` / `read ID` / `read-all` | Personal in-app inbox (`listener.read`, or an interactive session) |
| `notification subscriptions` / `set-subscriptions FILE` / `subscribe --channel CHANNEL [--event-kind KIND ...] [--minimum-severity LEVEL] [--disabled]` / `unsubscribe --channel` | Complete or targeted subscription management (`listener.read|write`, or an interactive session) |

## Administration (all 159 published admin operations)

| Command | Behavior |
|---|---|
| `admin reports catalog\|ingestion\|storage\|jobs\|providers\|quality [--from-millis] [--to-millis] [--timezone] [--out FILE]` | JSON/table or streamed server CSV |
| `admin reports completeness [--after CURSOR] [--limit N] [--out FILE]` | Release completeness gaps between observed source counts and committed memberships (ADR-0053); JSON/table or streamed CSV |
| `admin reports missing-release-artwork\|missing-artist-artwork [...]` | Owners with no current primary artwork (ADR-0054, ADR-0066) |
| `admin reports snapshots` / `snapshot ID` / `capture --kind` | Immutable report snapshots; `capture` creates one and is interactive-session-only |
| `admin jobs list [--state] [--kind] [--from-millis] ...` | Bounded job inventory |
| `admin jobs controls\|control\|schedules\|schedule-create\|schedule-update\|schedule-delete\|run-due` | Job controls and schedules; delete retires and retains history |
| `admin jobs show\|cancel\|retry\|progress\|events\|watch ID` | Job inspection, controls and SSE |
| `admin jobs enqueue-ingest\|enqueue-normalize VOLUME ...` | Native ingest/normalize enqueue for an active volume and safe inbound path |
| `admin storage volumes\|assets\|asset\|inbound\|inbound-reviews\|volume-update` | Volume, asset inventory/detail, inbound browse/diagnostics and inbound policy (interactive session only); `inbound-reviews` is read-only and requires both `admin_storage` and `admin_catalog` |
| `admin storage move\|enqueue-move\|quarantine\|release` | Verified move, queued move and quarantine lifecycle (interactive session only) |
| `admin catalog artist\|release\|track ...` | Aliases, locks, classification, metadata edits, Track credits/tags/write-back, asset lock, preferred asset, merge, quality, editorial genres, edit vocabulary, and permanent deletion (`delete ID [--delete-releases\|--delete-tracks] --yes`) |
| `admin catalog release alias-list ID [--limit] [--cursor]` / `alias-add ID --name NAME --scope SCOPE --yes` / `alias-update ID ALIAS --name NAME --scope SCOPE --yes` / `alias-delete ID ALIAS --yes` | Scoped Release alias administration (ADR-0098); mutations require `admin_catalog` and recent interactive authentication, and aliases never change Release identity |
| `admin ingest sidecar-inspector` / `admin ingest sidecar-inspect FILE` | Read-only sidecar format/bound manifest and bounded parse through the authoritative ingest parsers (ADR-0099); requires `admin_storage` and an interactive session, and the uploaded bytes are not stored or applied |
| `admin catalog merges\|merge-show ID` | Track merge journal and reversible entry detail; reversal uses `admin catalog split` |
| `admin catalog artist merges [--limit] [--cursor]` / `artist merge-show ID` | Artist merge report inventory and saved report detail (ADR-0074); reports are read-only |
| `admin catalog artist merge-preview ID --target-artist-id ID` | Read-only Artist merge preview: source/target, Releases and mapping suggestions; no write occurs |
| `admin catalog artist merge ID --target-artist-id ID --reason TEXT --mappings-file FILE --yes` | Reviewed one-way Artist merge; one explicit Release mapping per live source Release, `targetReleaseId: null` moves it under the target Artist; no split or undo |
| `admin catalog reviews\|review-show\|review-resolve\|reviews-delete\|corrections\|legacy\|quality\|match-decision\|split` | Review/correction/legacy/quality/identity workflows; `reviews-delete` removes queue items and linked Tracks (interactive session only) |
| `admin artwork upload\|fetch\|prune\|prune-cache\|owners\|owner-show\|searches\|search-show\|search-cancel\|find [--idempotency-key KEY]\|preview\|artist-summary\|providers\|lock\|unlock\|restore\|exclusions\|identity\|revoke-exclusion\|alternatives\|alternative-status\|alternative-preview\|alternative-select\|nightly-preview\|nightly-run` | Artwork administration, owner inventory/detail, proposed identity evidence, durable search batches, provider readiness, purpose locks, revision restore, rejected-image exclusions, queued review-only alternatives with status/preview/selection and nightly backlog controls; upload is raw JPEG/PNG/WebP (1 byte–the server-configured artwork maximum, default 50 MiB); fetch accepts public HTTPS image URLs (or a configured provider allowlist) |
| `admin providers circuits\|reset` | Provider circuit inspection/reset |
| `admin accounts list\|show\|profile\|update\|status\|grant\|revoke\|revoke-sessions` | Account lifecycle, profile/activity detail, display-name editing, capabilities and session revocation; disabling revokes sessions and automation credentials (interactive session only) |
| `admin accounts avatar-upload ID --file ... --yes\|avatar-show ID --out FILE\|avatar-delete ID --yes` | Custom account avatar upload, download and removal; JPEG/PNG up to the server-configured artwork maximum (default 50 MiB; interactive session only) |
| `admin accounts invitations\|invite ... --out FILE --yes\|cancel-invitation ID --yes\|reinvite ID --out FILE --yes` | Account invitation lifecycle, including a replacement invitation for an existing never-enrolled account; the one-time enrollment token is written only to a private `--out` file (interactive session only) |
| `admin storage inbound-action --volume V --path P --action retry\|ignore\|unignore\|metadata [--reason R] [--metadata-file FILE] [--yes]` | Retry, ignore/unignore or apply a bounded `melodee-metadata.json` override to a stuck inbound directory through `POST /api/v1/admin/storage/inbound/actions`; requires `admin_storage` and `admin_catalog` |
| `admin notifications list\|test --yes` | Sanitized delivery rows and a controlled test (`operations.read`/`operations.write` plus `admin_jobs`) |
| `admin now-playing [--limit N]` | Likely-playing Tracks across accounts and devices (`reporting.read` plus `admin_reports`) |
| `admin mail-diagnostics` | Redacted authentication mail delivery diagnostics (interactive session only) |
| `admin drop-janitor [--volume V] [--drop-directory DIR] [--latest] [--enforce --yes] [--timeout-seconds N]` | Report-only ADR-0067 inbound drop janitor through a transient job schedule (`operations.read|write` plus `admin_jobs`); `--enforce` is an explicit owner-gated request, never enabled by the CLI |
| `admin configuration` | Effective read-only environment configuration with secrets redacted (`operations.read` plus `admin_jobs`) |
| `admin doctor` | Bounded database, schema, clock, storage, job, SMTP, provider, compatibility and configuration checks (`operations.read` plus `admin_jobs`) |
| `admin metrics` | Prometheus text exposition (`operations.read` plus `admin_jobs`) |
| `admin api OPERATION_ID [--param K=V] [--query K=V] [--data JSON\|--data-file FILE] [--yes]` | Low-level typed operation dispatch by published operation id |
| `admin coverage` | Offline API-to-CLI coverage matrix with scope, response schema and live status |

Administrative commands require the credential scope **and** the matching account
capability. A 403 is surfaced as `SCOPE_REQUIRED`, `CAPABILITY_REQUIRED`,
`INTERACTIVE_SESSION_REQUIRED` or `AUTHORIZATION_DENIED`. The 1.17.0 transport
permits automation credentials on catalog/favorite/playback, reporting, operations,
provider and listener routes:

- `reporting.read` + `admin_reports` reads the report families and
  `admin now-playing`; report snapshot creation stays interactive-only.
- `operations.read|write` + `admin_jobs` covers jobs, schedules, job events,
  metrics, configuration, Doctor and `admin notifications list|test`.
- `catalog.admin.read|write` + `admin_catalog` covers catalog edits, reviews,
  corrections, quality, artwork, Artist merge preview/apply and both merge
  journals.
- `providers.read|write` + `admin_providers` covers provider circuits.
- Account, storage, ingest-sidecar-inspection and authentication-mail
  administration, report snapshot creation and review bulk-delete are
  **interactive-session-only**; no automation scope delegates them.
- Listener scopes (`listener.read|write`) cover the owning account's MQL,
  playlists, preferences/ratings/dislikes, user state, history, shares and
  personal notifications. Automation-token and compatibility-credential
  management require an interactive session.
- Sensitive catalog and administration mutations additionally require a recent
  interactive authentication (five-minute step-up window): merge, split,
  classification, aliases (Artist and Release), locks, asset lock, preferred
  asset, credits, genres, review resolution, match decisions, corrections,
  quality reassessment, legacy reconcile, provider reset, artwork prune and
  every account/storage mutation.
  An automation credential never satisfies step-up; `403
  reauthentication_required` is preserved as `server_code` and never retried.

## Local metadata diagnostics

These commands operate only on explicitly supplied local files. They do not read
profiles, credentials, server URLs or configuration, do not contact a server and
do not start an ingest. Server-oriented global flags are rejected with exit 2.

```bash
melodee --parse-sidecar "/home/steven/Music/Incoming/Example Album/rip.log"
melodee metadata parse-sidecar "/tmp/Example Album/rip.log"
melodee metadata parse-sidecar rip.log --verbose
melodee metadata parse-sidecar rip.log --explain
melodee metadata parse-sidecar rip.log -o json
melodee metadata parse-sidecar rip.log --parser generic.log
melodee metadata parse-sidecar rip.log --show-metadata
melodee metadata parse-sidecar rip.log --show-metadata --out /tmp/preview.json
```

The root shorthand and subcommand are one execution path. Single-file mode reads
only the named file even when it references other files. It does not inspect
adjacent audio. The default table reports the outcome and reason first, then file
size, encoding (marked inferred when appropriate), line count, parser and selection
rationale, application/version when known, fields with source locations, track
rows, warnings/errors, counts and the next action. Unknown values are shown as
`unknown`; text is sanitized for terminal controls and bidirectional overrides.
`--verbose` adds candidate and rejected-parser evidence. `--explain` prints the
recorded decode, detection, parsing and resolution events.

`--parser ID` forces one registered parser for diagnosis, records that it was
forced and still reports normal detection. Limits and validation are unchanged.
Unknown IDs are usage errors. `-o json` emits the versioned diagnostic report,
including unsuccessful parses, with stable outcome and reason codes, severity,
location, field, parser, counts and bounded evidence. It is not the metadata
document schema. No ANSI is emitted in machine output.

`--show-metadata` emits only the validated normalized v2 contribution. Warnings
go to stderr. If no descriptive contribution exists (for example an SFV/AccurateRip
inventory), it emits nothing and explains why. It never creates overrides or
imports unrelated evidence. `--out FILE` writes the selected report or document
atomically and refuses an existing file, a symlink or the input itself. It writes
only when requested and never writes into an inbound directory automatically.

Outcome and exit mapping:

| Outcome | Exit |
|---|---:|
| `SUCCESS` | 0 |
| `PARTIAL` | 0, or 4 with `--strict` |
| `UNSUPPORTED_FORMAT`, `UNSUPPORTED_VERSION`, `AMBIGUOUS`, `MALFORMED`, `NO_METADATA`, `DECODE_FAILED`, `LIMIT_EXCEEDED` | 4 |
| `IO_ERROR` | 5 |
| Invalid invocation, unknown parser, incompatible output combination | 2 |

Companion commands:

```bash
melodee metadata parsers list [-o json]
melodee metadata parsers show eac.log [-o json]
melodee metadata inspect "/tmp/Example Album" [-o json]
melodee metadata generate "/tmp/Example Album" [--out /tmp/release.md.json]
melodee metadata validate /tmp/release.md.json [-o json]
melodee metadata scan /home/steven/Music --recursive --report-unsupported [-o json]
```

`parsers list` reports actual registered IDs, supported observed versions,
extensions and capabilities. `parsers show` explains the family, detection,
limitations and fields. `inspect` is read-only and reports source outcomes,
resolved fields, tracks, conflicts, missing required fields and likely review
reasons. It also reports that local directory inspection did not probe embedded
tags. `generate` emits v2 JSON only when there is a contribution and refuses empty
output. `validate` distinguishes schema validity from release readiness, reports
field paths, handles legacy and explicit v2 separately, and does not apply
corrections. `scan` has aggregate entry/candidate/release/byte budgets, skips
symlinks, continues after malformed files, sorts locations deterministically and
reports truncation. Its exit is 0 when all inspected candidates are successful or
partial, 4 when any is unsupported/failing or the survey truncated, and 5 when
traversal or a file read failed.

Paths in the native binary are local host paths. The `./melodee` wrapper runs the
CLI container with its mounted workspace; use paths inside that mount (typically
relative to the workspace). The wrapper does not mount arbitrary host directories
or secrets to imitate native access. A container command cannot diagnose a host
path outside the mounted workspace.

## Global behavior

Global flags: `--output/-o table|json|csv`, `--config`, `--server`, `--profile`,
`--token-file`, `--allow-http`, `--ca-file`, `--timeout-secs` (1–120), plus the
standard `-h/--help` and `-V/--version`. A
credential is read, in order, from `--token-file`, `MELODEE_AUTOMATION_TOKEN`, or
the encrypted stored login for the selected profile/server. It is never a CLI
value or config field. `auth login`/`logout` refuse to run while an explicit token
source is active. A bearer is sent only to a loopback or HTTPS origin.
`--profile` and `--server` conflict; token/profile/server flags do not apply to
local-only commands. `--ca-file` (or `MELODEE_CA_FILE` / `MELODEE_CA_BUNDLE` /
`SSL_CERT_FILE`) adds private-CA roots only; certificate verification is always
on and no flag disables it.

Destructive or sensitive operations print the target and require `--yes`; no
request is sent without it. Non-idempotent calls are never retried except the
single interactive-session refresh retry after a `401`, which is safe because the
server rejected the request before executing it. Reports can be written with
`--out`; `-o csv` streams the server CSV without buffering the whole body.
Destroyed stdout pipes are handled without a panic.

JSON object reports are the contract output. List reports carry `items` +
`next_cursor` or grouped `artists`/`releases`/`tracks`; table output renders typed
rows and CSV renders a record projection, neither a lossless native export.
Table controls and bidi overrides are escaped. Diagnostics go to stderr.

Exit codes: 0 success, 2 usage, 3 configuration or missing/invalid token source,
4 invalid input/limit/unsupported local schema or failed local verification,
5 I/O, 6 transport/HTTP or server error, 7 contract/version mismatch or malformed
response.

Server errors preserve the upstream machine code and correlation id, for example:

```json
{"code":"SCOPE_REQUIRED","message":"catalog.favorite.write scope required","server_code":"forbidden","http_status":403,"request_id":"…"}
```

A successful `legacy verify` is not a migration; a search/read is not canonical
resolution; a favorite mutation is explicit state, not an import; a preview is
not an apply. Browser-owned operations (WebAuthn registration/assertion
ceremonies, Google browser callbacks, device approval, contact verification,
password recovery, installation UI) are not exposed as CLI commands; their
supported alternatives are the Auth UI or Admin UI.
