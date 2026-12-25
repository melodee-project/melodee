---
title: "Administration and reporting"
sidebar_label: "Administration"
slug: "/melodee-cli/administration/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-cli" data-source-path="cli">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/cli">melodee-project/melodee</a> under <code>cli/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.14</code>. License MIT. Status: source candidate 2026.12.14; container image published to GHCR with a pinned digest; native release archives remain unpublished and unsigned; complete gate and disposable live suite are the qualification authority; not production-qualified. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

`melodee admin` is the scriptable administrative surface over the published
native API. It never accesses PostgreSQL or media volumes directly. Every one of
the **159** administrative operations in the pinned 1.17.0 contract has a reviewed
command path; `melodee admin coverage` is the authoritative offline matrix
([committed copy](https://github.com/melodee-project/melodee/blob/main/cli/design/C6-COVERAGE.md)).

## Scopes and capabilities

Administrative access needs both a credential scope and an account capability:

| Scope | Typical commands | Capability |
|---|---|---|
| `reporting.read` | `admin reports ...` (reads), `admin now-playing` | `admin_reports` |
| `operations.read` | job controls/schedules/collection/events, metrics, configuration, Doctor, notifications inventory | `admin_jobs` |
| `operations.write` | job controls, run-due, enqueue-ingest/enqueue-normalize, notifications test | `admin_jobs` |
| `catalog.admin.read` | reviews/review evidence, locks, track quality, legacy fields, quality calibration, Artist merge journal | `admin_catalog` |
| `catalog.admin.write` | aliases, edits, corrections import, classification, Track/Artist merge (including preview)/split, artwork mutation, editorial genres | `admin_catalog` |
| `providers.read` / `providers.write` | provider circuits list / reset | `admin_providers` |
| — (interactive session) | accounts, storage, report snapshot capture, review bulk-delete, auth mail diagnostics | `admin_accounts`, `admin_storage`, `admin_reports`, `admin_catalog` as applicable |

A token never grants a capability the account lacks. If the API rejects a request,
the CLI distinguishes `SCOPE_REQUIRED` from `CAPABILITY_REQUIRED` when the
server's message permits it and preserves the request id. Never assume an admin
account has every capability. Account, storage, authentication-mail, report
snapshot creation and review bulk-delete routes are deliberately interactive-only:
no automation scope delegates them, so a device credential cannot reach them
regardless of its scopes.

Sensitive mutations also require a **recent interactive authentication** (a
five-minute step-up window measured from the session's original authentication,
not from a rotation or refresh): Track and Artist merge, split,
classification, aliases, field locks, asset lock, preferred asset, Track credits
and genres, review resolution, match decisions, corrections import, quality
reassessment, legacy reconcile, provider circuit reset, artwork prune/prune-cache,
and every account/storage mutation. Artist merge preview is a POST under
`/merge/` and therefore needs the same step-up. An automation credential can never
satisfy step-up; the server returns `403` with code `reauthentication_required`,
which the CLI preserves as `server_code` without retrying. Sign in again with a
native interactive session before such a mutation.

## Reports

```bash
# JSON (machine-readable) and table on a terminal
melodee admin reports catalog -o json
melodee admin reports ingestion --from-millis 1764547200000 --to-millis 1765152000000 --timezone UTC

# Server-generated, formula-safe CSV streamed to a file (no in-memory report)
melodee admin reports catalog -o csv --out catalog.csv

# Snapshots
melodee admin reports snapshots
melodee admin reports capture --kind catalog
melodee admin reports snapshot <snapshot-id> -o json
```

Report families are `catalog`, `ingestion`, `storage`, `jobs`, `providers` and
`quality`. `--from-millis` and `--to-millis` are inclusive epoch milliseconds;
the range defaults to 30 days and is capped at 366 days. `--timezone` is an IANA
name (default UTC) and maps instants to local calendar days. Reversed/overlong
ranges are 400 `invalid_range`; an invalid timezone is 422 `invalid_input`. JSON
and CSV use the same range and buckets. `--out` writes the selected format; with
`-o csv` the server body is copied directly. JSON diagnostics never enter
stdout.

`admin reports completeness --after CURSOR --limit N` is cursor-paged and compares
observed source counts with committed catalog memberships (ADR-0053);
`missing-release-artwork` and `missing-artist-artwork` list owners with no current
primary artwork (ADR-0054, ADR-0066) and support the same range, timezone and
CSV/`--out` shape. `admin reports capture --kind KIND` writes an immutable
snapshot and is interactive-session-only; listing and reading snapshots stay
reporting reads.

## Jobs, storage inventory and accounts

```bash
melodee admin jobs list --state failed --kind cleanup --limit 20
melodee admin jobs controls
melodee admin jobs control cleanup --enable --resume \
  --max-running 2 --timeout-ms 60000 --max-attempts 3 --expected-revision 1
# --disable/--pause select the other states; --priority-delta, --retry-delay-ms
# and --batch-size tune the control.
melodee admin jobs schedules
melodee admin jobs schedule-create cleanup --interval-ms 3600000 \
  --next-run-at-millis 1765152000000 --overlap-policy coalesce
melodee admin jobs run-due
melodee admin jobs show <job-id>
melodee admin jobs events <job-id> -o json     # one snapshot
melodee admin jobs watch <job-id>              # follow SSE until Ctrl-C
melodee admin jobs progress <job-id> --stage copy --percent 40
melodee admin jobs retry <job-id> --reason "transient failure cleared"
melodee admin jobs cancel <job-id> --reason "maintenance" --yes

# Queue native ingest/normalize work against an active volume.
melodee admin jobs enqueue-ingest <volume-id> --source-path release-dir \
  --generation 5 --current-year 2026 --main-artist-kind group --credit-kind group
melodee admin jobs enqueue-normalize <volume-id> \
  --source-path staged/source.wav --output-path staged/normalized.mp3
```

`events` reads one SSE snapshot; `watch` follows the stream and treats premature
termination as an error. `enqueue-ingest` and `enqueue-normalize` are native
job-creation operations, not direct database writes: the API validates the active
volume and a safety-checked relative inbound path, then queues durable work.
Schedules and run-due remain available for recurring work. `admin drop-janitor`
inspects the ADR-0067 inbound drop health and triggers the report-only janitor
through a transient job schedule it retires afterwards; `--latest` prints the
last dry-run report instead. `--enforce` is an owner-gated request (the server
switch must also be enabled) and requires `--yes`; the CLI never enables enforce
mode itself. Job ids come from an
enqueue response, schedule/worker state or reports. `schedule-delete` retires the
schedule rather than physically deleting it: active listings hide it, occurrence,
job and audit history remain, repeat deletion is idempotent (204), and an unknown
schedule is 404. It still requires `--yes`.

## Storage

```bash
melodee admin storage volumes
melodee admin storage assets --preferred --limit 20
melodee admin storage inbound --volume <volume-id> [--path relative/dir]
melodee admin storage inbound-reviews --volume <volume-id> [--path relative/dir] \
  [--limit 50] [--review-limit 50]
melodee admin storage volume-update <volume-id> --status online --priority 10 \
  --expected-owner-epoch 3 --yes
melodee admin storage move <asset-id> --target-volume-id <volume-id> \
  --target-owner-epoch 3 --yes
melodee admin storage enqueue-move <asset-id> --target-volume-id <volume-id> --yes
melodee admin storage quarantine <asset-id> --yes
melodee admin storage release <asset-id>
```

Storage administration is interactive-session-only: no automation scope delegates
the storage route family. `inbound-reviews` is read-only, requires both
`admin_storage` and `admin_catalog`, rejects absolute/traversal paths and bounds
`--limit`/`--review-limit` to 1..=200; it reports open review reasons, matching
review rows, exact-path watcher/ingest state and the latest watcher scan (ADR-0093).
`move` and `enqueue-move` require a second mounted volume and an accepted target
epoch; both are exercised by the disposable harness with two mounted volumes.
Quarantine is audited and removes playability until release. Integrity
verification is exposed through the job handler surface; there is no separate
storage-integrity list endpoint.

## Accounts, metrics and notifications

```bash
melodee admin accounts list -q owner
melodee admin accounts show <account-id>
melodee admin accounts profile <account-id> --timezone America/Chicago
melodee admin accounts status <account-id> --status disabled --yes   # revokes sessions + automation credentials
melodee admin accounts grant <account-id> --capability admin_reports --yes
melodee admin accounts revoke <account-id> --capability admin_reports --yes
melodee admin accounts revoke-sessions <account-id> --yes

melodee admin metrics            # Prometheus text on stdout
melodee admin notifications list
melodee admin notifications test --yes   # operations.write + admin_jobs
```

`admin accounts profile` returns the account's detailed profile, activity,
statistics window and devices; like every account route it requires an
interactive session, not an automation scope. `admin accounts update` edits
display-name metadata and the `avatar-upload|avatar-show|avatar-delete` commands
manage the custom account avatar (JPEG/PNG up to the server-configured artwork
maximum, default 50 MiB).

`admin jobs list` requires `operations.read` (plus the `admin_jobs` capability);
`admin notifications list` and `admin notifications test` require
`operations.read`/`operations.write` plus the `admin_jobs` capability. Account
status changes are guarded by the server (`409 cannot_change_own_status`,
`409 last_account_administrator`); these are not retried. Disabling an account
revokes its sessions and automation credentials immediately. `admin metrics`
requires `operations.read` plus the `admin_jobs` capability.

## Configuration, Doctor, presence and mail diagnostics

```bash
melodee admin configuration -o json   # redacted effective environment
melodee admin doctor -o json          # bounded system checks with remediation
melodee admin now-playing --limit 50  # reporting.read + admin_reports
melodee admin mail-diagnostics        # interactive session + admin_accounts
```

`admin configuration` is a read-only projection with secrets redacted;
`admin doctor` runs bounded database, migration, clock, storage, job, SMTP,
provider, compatibility and environment-warning checks and never mutates
anything. Both require `operations.read` plus `admin_jobs`. `admin now-playing`
lists likely-playing Tracks across accounts and devices and requires
`reporting.read` plus `admin_reports`. `admin mail-diagnostics` returns redacted
authentication mail-delivery rows and is interactive-session-only, because the
authentication route family is never delegated to an automation credential.

## Catalog editing, invitations and the merge journal

`admin catalog vocabulary` returns the server-owned Artist kinds, Release
classifications and credit roles. `admin catalog artist|release|track update`
sends an optimistic-concurrency edit body with `--revision`; `admin catalog
track credits` replaces the structured credit array from a validated JSON file.
`admin catalog merges` and `merge-show` expose the Track merge journal and its
recoverable detail. Catalog mutations require `--yes` and the appropriate
`catalog.admin.write` scope plus `admin_catalog` capability; the read-only Artist
merge preview is the exception (no `--yes`, but it still requires a recent
interactive sign-in because it is a POST under `/merge/`).

Account invitations use `admin accounts invitations`, `invite`,
`cancel-invitation` and `reinvite`. The create and re-issue responses contain a
one-time enrollment token: the CLI writes the complete response to the private
`--out` file (mode 0600) and prints only redacted metadata, never the token.
`reinvite` targets an existing account that was provisioned but never enrolled a
verified contact, passkey or linked identity; it keeps the account and its
grants, supersedes any pending or lost token and returns the replacement one.
The server refuses an enrolled account with a conflict. The invitee completes the
flow with the non-administrative `auth accept-invitation
--invitation-token-file`, which stores a rotating native session in the OS
credential store.

### Artist merges

```bash
melodee admin catalog artist merge-preview <source-artist-id> \
  --target-artist-id <target-artist-id> -o json
melodee admin catalog artist merge <source-artist-id> \
  --target-artist-id <target-artist-id> --reason "duplicate artist" \
  --mappings-file mappings.json --yes
melodee admin catalog artist merges --limit 20
melodee admin catalog artist merge-show <merge-id>
```

`mappings.json` is a JSON array covering every live source Release:

```json
[
  {"sourceReleaseId": "<release-id>", "targetReleaseId": "<target-release-id>"},
  {"sourceReleaseId": "<other-release-id>", "targetReleaseId": null}
]
```

`null` moves that Release under the target Artist. The preview is a read-only
POST to `/api/v1/admin/artists/{sourceArtistId}/merge/preview` that reports
source/target, both Release sets and mapping suggestions; it needs
`catalog.admin.write` (the route is a POST), `admin_catalog` and a recent
interactive sign-in (step-up), but no `--yes`.
The merge itself is one-way, audited and saved as an Artist merge report
(ADR-0074): there is no split or undo, and only the report remains for recovery.
This Artist merge report is distinct from the Track merge journal
(`admin catalog merges`), which records reversible Track merges. Never send a
merge without reviewing its preview.

## Catalog administration

```bash
melodee admin catalog track locks <track-id>
melodee admin catalog track lock <track-id> title --value "Corrected" --reason "evidence"
melodee admin catalog track unlock <track-id> title
melodee admin catalog track asset-lock <track-id> --reason "keep master"
melodee admin catalog track asset-unlock <track-id>
melodee admin catalog track merge <from-id> --target-track-id <to-id> --reason "duplicate" --yes
melodee admin catalog split <merge-id> --reason "reverted" --yes
melodee admin catalog release classify <release-id> --classification studio \
  --expected-revision 2 --reason "audit" --yes
melodee admin catalog reviews
melodee admin catalog review-show <review-id>       # evidence, candidates, actions, locks
melodee admin catalog review-resolve <review-id> --state resolved \
  --note "source corrected" --yes
melodee admin catalog corrections export --out corrections.json
melodee admin catalog corrections import corrections.json            # dry-run
melodee admin catalog corrections import corrections.json --apply --yes
melodee admin catalog legacy track-fields
melodee admin catalog legacy preview legacy.json
melodee admin catalog legacy reconcile legacy.json
melodee admin catalog quality calibration
melodee admin catalog quality reassess --limit 100
melodee admin catalog track genres <track-id> --genre Rock --yes
melodee admin catalog artist update <artist-id> --revision 2 \
  --display-name "Björk" --sort-name "Björk" --kind person --yes
melodee admin catalog track credits <track-id> --revision 2 \
  --credits-file credits.json --yes
melodee admin catalog track update <track-id> --revision 2 --title "Corrected" \
  --sort-title "Corrected, The" --comment "vinyl master" --bpm 128 \
  --membership-id <membership-id> --disc-number 1 --position 3 \
  --release-id <release-id> --release-revision 4 --release-year 1999 --yes
# Release-context fields: --release-title, --release-main-artist, --original-year,
# --main-artist-id, --display-title and --addition/--no-addition.
melodee admin catalog track tags <track-id> [--membership-id <membership-id>]
melodee admin catalog track write-tags <track-id> --revision 2 \
  [--membership-id <membership-id>] --yes
melodee admin catalog match-decision --scope-namespace musicbrainz \
  --scope-value <id> --subject-kind track --subject-id <track-id> --decision accept \
  --reason "evidence" [--evidence-ref <ref>]
```

Corrections default to dry-run; `--apply` requires `--yes`. Legacy preview and
reconcile are bounded/no-write where upstream documents it. Merge/split and
classification preserve canonical identities and revisions; the CLI does not
perform local identity resolution.

## Artwork and providers

```bash
melodee admin artwork upload artist <artist-id> --file cover.jpg --yes
melodee admin artwork fetch artist <artist-id> --url https://provider.example/cover.jpg --yes
melodee admin artwork prune --keep-revisions 2 --yes
melodee admin artwork prune-cache --max-bytes 67108864 --yes
melodee admin artwork owners --owner-kind release --owner-id <release-id>
melodee admin artwork owner-show <artwork-id>
melodee admin artwork searches
melodee admin artwork search-show <search-id>
melodee admin artwork find --owner-kind release --owner-id <release-id> --purpose front --idempotency-key <key> --yes
melodee admin artwork preview --owner-kind release --owner-id <release-id> --purpose front
melodee admin artwork artist-summary <artist-id> --purpose front
melodee admin artwork providers
melodee admin artwork lock release <release-id> --purpose front --reason "manual cover" --yes
melodee admin artwork unlock release <release-id> --purpose front --yes
melodee admin artwork restore release <release-id> --artwork-id <old-id> --expected-artwork-id <current-id> --expected-revision N --yes
melodee admin artwork identity release <release-id>
melodee admin artwork exclusions release <release-id>
melodee admin artwork revoke-exclusion release <release-id> <exclusion-id> --yes
melodee admin artwork nightly-preview
melodee admin artwork nightly-run --yes
melodee admin artwork alternatives release <release-id> --purpose front --yes
melodee admin artwork alternative-status <request-id>
melodee admin artwork alternative-preview <candidate-id> --out preview.jpg
melodee admin artwork alternative-select <candidate-id> --intent replace --expected-artwork-id <current-id> --expected-revision N --reason incorrect --yes
melodee admin providers circuits
melodee admin providers reset <host> --yes
```

The artwork search commands submit durable worker batches; `find` and `preview`
accept one explicit owner or `--all-missing --artist-id <id>` for a complete
Release discography. `nightly-preview` makes no provider calls or artwork
changes, while `nightly-run --yes` admits one bounded manual sweep. Lock,
restore, exclusion revocation, alternative search and alternative selection
require the same operator confirmation as other mutating commands. Review
alternatives are transient and server-previewed; the CLI never fetches a
provider image URL or receives provider credentials.

`artwork upload` sends the file bytes unchanged as `image/jpeg`, `image/png` or
`image/webp` (1 byte–the server-configured artwork maximum, default 50 MiB; a
`.webp` file is sent as `image/webp`); the server rejects malformed images,
dimensions above 12,000 px and images above 80,000,000 pixels without creating
artwork rows. `artwork fetch`
uses the typed image URL request and downloads a public HTTPS image for the
owner. `artwork show` retrieves a published
100/250/500 px immutable JPEG variant with a private `--out` file, reports bytes,
`ETag` and cache headers, and supports `--if-none-match`; a 304 leaves an
existing destination untouched.

Artwork fetch accepts any public HTTPS image URL by default. Setting
`MELODEE_ARTWORK_PROVIDER_HOSTS` restricts it to the listed hosts; loopback HTTP
is accepted only for an explicitly allowlisted loopback host in controlled
tests. Private, loopback and link-local destinations, credentials in URLs and
redirects are rejected, and responses are bounded to the server-configured
artwork maximum (default 50 MiB) and validated as JPEG/PNG. Repeated failures open the host circuit and `providers reset` clears
it.

## Low-level operation access

```bash
melodee admin api adminReportCatalog -o json
melodee admin api adminCancelJob --param job_id=<uuid> \
  --data '{"reason":"operator request"}' --yes
```

`admin api` validates the operation id against the pinned contract, requires all
path parameters and a body when the operation declares one, and requires `--yes`
for non-GET operations. Prefer the named commands.

## Automation and exit behavior

JSON is written to stdout; confirmations/progress/errors go to stderr. Exit codes
are stable (0 success, 2 usage, 3 configuration, 4 invalid/confirmation, 5 I/O,
6 transport/authorization/server, 7 contract). Destructive calls are never
retried. Use a private token file or `auth login`; never pass a token as an
argument.
