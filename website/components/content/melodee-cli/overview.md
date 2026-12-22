---
title: "Melodee CLI"
sidebar_label: "Overview"
slug: "/melodee-cli/overview/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-cli" data-source-path="cli">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/cli">melodee-project/melodee</a> under <code>cli/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.11</code>. License MIT. Status: source candidate 2026.12.11; container image published to GHCR with a pinned digest; native release archives remain unpublished and unsigned; complete gate and disposable live suite are the qualification authority; not production-qualified. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

> Native command-line access to Melodee's Canonical Music Architecture.

[![API design](https://img.shields.io/badge/CMA-design%200.2.0-285e9a)](https://github.com/melodee-project/melodee/tree/main/api)
[![Contract](https://img.shields.io/badge/OpenAPI-1.17.0-2f6f44)](https://github.com/melodee-project/melodee/blob/main/cli/contracts/openapi/README.md)
[![Version](https://img.shields.io/badge/CLI-2026.12.11-6f42c1)](https://github.com/melodee-project/melodee/blob/main/cli/VERSION)
[![Rust](https://img.shields.io/badge/Rust-1.100.1-orange?logo=rust)](https://github.com/melodee-project/melodee/blob/main/cli/rust-toolchain.toml)
[![License](https://img.shields.io/badge/license-MIT-blue)](https://github.com/melodee-project/melodee/blob/main/cli/LICENSE)

**Status: distribution 1.17.0, CLI source 2026.12.11.** The `2026.12.11` CLI
container image is pending publication to GHCR and pinning by immutable digest
in [`versions.lock.json`](https://github.com/melodee-project/melodee/blob/main/versions.lock.json) for this release. Native release
archives remain unpublished and unsigned. The unfiltered gate is the local
qualification authority. Live-qualification evidence was recorded at the
`v1.0.0` baseline, and re-qualification against the current 1.17.0 pin is pending. The executable is `melodee`; it
never accesses the Catalog database or storage volumes through server operations and never
evaluates MQL or canonical identity locally. Local metadata diagnostics read only the
explicitly named files and have no catalog or ingest authority.

The CLI implements the native API **1.17.0** contract surface authorized for a client:

- **C0–C2** configuration profiles, environment/CLI overrides, bounded transport,
  doctor/health, shell completion, local playlist/concert drafts, and schema-1
  historical archive verification.
- **C3** contract negotiation, search, Artist/Release/Track browsing, artwork and
  favorites.
- **C4** device authorization (scoped 30-day automation credential), encrypted
  Linux OS credential storage, status, refresh/logout, and a separate native
  interactive magic-link session with rotation.
- **C5** server-owned MQL (registry/validate/execute/preview), static/dynamic/
  concert playlists (occurrence-preserving, revision-bound, import/export),
  independent favorites/ratings/dislikes, preferences and genre exclusions,
  autoplay, listening history/statistics, and two-phase user-state portability.
- **C6** all **159** administrative operations: reports/CSV/completeness and
  missing-artwork, jobs/schedules/SSE and inventory, storage
  volumes/assets/inbound/moves/quarantine, release alias management and
  read-only sidecar inspection, catalog admin and review evidence,
  corrections/legacy/quality, `admin catalog artist merge-preview`,
  `artist merge`, `artist merges` and `artist merge-show` (one-way Artist merge
  reports, distinct from the reversible Track merge journal), artwork discovery
  and replacement, providers,
  account lifecycle/capabilities/sessions/invitations, configuration and Doctor
  checks, now-playing, mail diagnostics, notifications, metrics and generic typed
  dispatch.
- **C7** deterministic Linux x86_64/ARM64 packaging preparation, checksums,
  completions, release metadata, CI verification and upgrade/rollback runbooks.

A disposable harness pins the committed API revision (`HEAD` by default), builds
an isolated PostgreSQL cluster, temporary Storage Volumes and synthetic media,
then drives the compiled CLI over HTTP only. See
[live qualification](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/C3-LIVE.md).

## Local metadata diagnostics

```bash
melodee --parse-sidecar "/home/steven/Music/Incoming/Example Album/rip.log"
melodee metadata parse-sidecar rip.log --explain
melodee metadata parse-sidecar rip.log -o json
melodee metadata inspect "/path/to/Example Album"
melodee metadata scan /path/to/Music --recursive --report-unsupported
```

These commands work without a server, credentials, PostgreSQL, audio or a network.
They use the same parsers and field resolver as automatic metadata discovery. The
default report explains the selected parser, extracted values and source lines,
ignored values, issues and next action; `--show-metadata` emits only a normalized
v2 contribution. No local command ingests anything. See
[commands](/components/melodee-cli/commands/#local-metadata-diagnostics) for outcomes, exit codes,
safe export and the parser/validation/scan companions. The `./melodee` container
wrapper sees only its mounted workspace, not arbitrary host paths.

## Start here

```bash
cargo fmt --all
python3 scripts/do-prechecks.py
cargo install --locked --path .
melodee --help
melodee version -o json
```

The complete gate validates the vendored OpenAPI artifact/drift, docs/fixtures,
Python syntax, hygiene, CalVer metadata, locked metadata, toolchain, formatting,
Clippy, build, tests, dependency licence/ban/source policy, RustSec advisories and
release packaging. Missing tools, warnings or advisories fail; they are not
skipped. See [verification evidence](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/VERIFICATION.md).

## Authentication

```bash
melodee profile add home --url https://melodee.example.test

# Device grant: scoped, 30-day automation credential. Not refreshable.
melodee --profile home auth login --scope catalog.read --scope catalog.favorite.write
melodee --profile home auth status --verify

# Native interactive session: rotating, account-rights, for account security
# and the routes the transport keeps session-only. Listener state can instead be
# reached by a device credential with listener.read/listener.write.
melodee --profile home auth login --method magic-link --email you@example.test
melodee --profile home auth refresh

melodee --profile home auth logout
```

Both credential families are stored with Linux user-scoped `systemd-creds`
(systemd 256+), never in TOML, arguments, stdout or logs, with no plaintext
fallback. The device grant is **not** a refreshable session; the CLI never
refreshes it. The magic-link session is a separate published native path with
single-flight rotation and one bounded retry after a `401`. Browser approval,
passkey ceremonies, Google browser callbacks and recovery remain browser-owned.

Unattended automation credentials are supported without the OS store:

```bash
# Disposable/isolated test or automation only; never commit or log it.
export MELODEE_AUTOMATION_TOKEN="$(cat /run/secrets/melodee-test-token)"
# Or a regular file with mode 0600:
melodee --token-file ~/.config/melodee/token favorite list
```

Tokens are sent only as a bearer header to loopback or HTTPS origins, never
through redirects or to another origin. One-time share/automation/compatibility
secrets are written only to private `--out` files.

## Examples

```bash
melodee server status -o json
melodee server capabilities -o json
melodee doctor

melodee search 'Étoile' --limit 10
melodee release show <release-id> -o json
melodee track show <track-id> -o json
melodee favorite add <track-id>
melodee artwork show <artwork-id> --revision 1 --size 250 --out cover.jpg

# C5 listener state (listener.read|write automation or an interactive session)
melodee mql fields
melodee mql validate "artist.name = 'Björk' and preference.rating >= 4"
melodee mql execute "genre.name in ['Rock', 'Pop']" --limit 25
melodee playlist create --title "Live" --kind concert \
  --concert-date 2026-12-31 --concert-venue "Hall"
melodee playlist add-entry <playlist-id> --track <track-id> --revision 1 \
  --section encore --note guest
melodee playlist add-entry <playlist-id> --track <track-id> --revision 2   # deliberate repeat
melodee playlist export <playlist-id> --out playlist.json
melodee playlist import playlist.json --mode create --idempotency-key import-1

# Dynamic definitions: personal native routes or catalog administration.
melodee playlist create --title "Your Favorites" --kind dynamic \
  --mql "preference.favorite = true" --scope personal \
  --order random --max-tracks 100 --active true
melodee playlist list --scope personal --state active
melodee playlist show <playlist-id> --scope personal          # metadata, no evaluation
melodee playlist preview <playlist-id> --revision 3 --mode explicit --page-size 25
melodee playlist preview --file definition.json --scope personal --mode automatic
melodee playlist activate <playlist-id> --revision 3
melodee playlist deactivate <playlist-id> --revision 4
melodee playlist export <playlist-id> --format definition --revision 4 --out definition.json
melodee playlist snapshot <playlist-id> --evaluation <evaluation-id> --out snapshot.json
melodee playlist import definition.json --format definition --scope personal --mode create --preview
melodee playlist import --format definition --scope personal --plan <plan-id> --apply \
  --idempotency-key import-1 --ack default_result_policy
melodee playlist import snapshot.json --format snapshot --mode create --preview
melodee listener community-sharing show
melodee listener community-sharing set true --revision 0

melodee listener rating set <track-id> 5
melodee listener dislike set <track-id>
melodee listener preferences exclude-genre <genre-id>
melodee playback autoplay --limit 10
melodee playback report --track <track-id> --event-id play-1 --played-ms 180000 \
  --completion completed
melodee history list --limit 20
melodee history stats --timezone America/Chicago

melodee state export --out state.json
melodee state inspect state.json
melodee state preview state.json --mapping legacy-track-1=<track-id> \
  --idempotency-key migration-1
melodee state apply <plan-id> --revision 1 --yes

melodee share create --target-kind playlist --target-id <playlist-id> \
  --expires-in-days 7 --out share.json --yes
melodee share view --token-file share-token

# C6 administration (scope + account capability)
melodee admin reports catalog -o json
melodee admin reports catalog -o csv --out catalog.csv
melodee admin jobs list --state failed
melodee admin jobs watch <job-id>
melodee admin storage assets --preferred
melodee admin storage inbound --volume <volume-id>
melodee admin storage inbound-reviews --volume <volume-id>
melodee admin catalog review-show <review-id>
melodee admin catalog track genres <track-id> --genre Rock --yes
melodee admin accounts list
melodee admin accounts status <account-id> --status disabled --yes
melodee admin metrics
melodee admin coverage

melodee playlist validate docs/examples/playlist.json
melodee concert validate docs/examples/concert.json -o json
melodee legacy verify /path/to/legacy-user-state.zip -o json
melodee mql inspect docs/examples/legacy-mql.json
melodee completion bash
```

## Verification

- Fast tests: unit + controlled loopback mocks; no database, network or service.
- Real-service qualification: `python3 scripts/c3/live.py` checks out the pinned
  API revision, verifies the built artifact digest against the CLI pin, creates
  isolated PostgreSQL, two temporary Storage Volumes and synthetic media, logs in
  via the device grant and a loopback SMTP magic link, exercises C3–C6 over HTTP
  only, runs upstream server tests, measures resources and removes everything.
  The sanitized recorded report is
  [C3-LIVE-REPORT.json](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/C3-LIVE-REPORT.json) (v1.0.0 baseline).
- Flagship mapping: [S1-06 CLI proof](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/S1-06-CLI-PROOF.md).
- Evidence: [C4 authentication](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/C4-AUTH.md),
  [C5 listener state](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/C5-LISTENER-STATE.md),
  [C6 administration](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/C6-ADMIN.md),
  [admin coverage](https://github.com/melodee-project/melodee/blob/main/cli/design/C6-COVERAGE.md),
  [C7 release](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/C7-RELEASE.md),
  [historical contract audit (1.0.0)](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/CONTRACT-AUDIT-1.0.0.md).
- Reproducible packaging: `SOURCE_DATE_EPOCH=0 ./scripts/package-release.sh`;
  verify with `./scripts/package-release.sh --check`.

## Documentation

| Guide | Content |
|---|---|
| [Installation](/components/melodee-cli/installation/) | Binary/source install, completions, credential-store prerequisite, upgrade/rollback |
| [Configuration](/components/melodee-cli/configuration/) | Profiles, credential families, session rotation, transport security |
| [Commands](/components/melodee-cli/commands/) | Complete command surface, output and exit codes |
| [Administration](/components/melodee-cli/administration/) | All 159 admin operations, scopes/capabilities, safeguards |
| [Migration](/components/melodee-cli/migration/) | Portable user-state workflow and historical archive verification |
| [Development](https://github.com/melodee-project/melodee/blob/main/cli/docs/development.md) | Gate, contract pinning, live harness, packaging |
| [Release preparation](https://github.com/melodee-project/melodee/blob/main/cli/release/README.md) | CalVer, artifacts, reproducibility, signing preparation |

## Design and implementation

| Document | Purpose |
|---|---|
| [PRD](https://github.com/melodee-project/melodee/blob/main/cli/design/PRD.md) | Product scope and numbered requirements |
| [SPEC](https://github.com/melodee-project/melodee/blob/main/cli/design/SPEC.md) | CLI boundaries, contracts, security and formats |
| [IMPLEMENTATION](https://github.com/melodee-project/melodee/blob/main/cli/design/IMPLEMENTATION.md) | Dependency-ordered work packets and acceptance |
| [ROADMAP](https://github.com/melodee-project/melodee/blob/main/cli/design/ROADMAP.md) | Cross-repository milestones |
| [ACCEPTANCE](https://github.com/melodee-project/melodee/blob/main/cli/design/ACCEPTANCE.md) | Observable success and failure cases |
| [STATUS](https://github.com/melodee-project/melodee/blob/main/cli/design/STATUS.md) | Implementation, verification and qualification ledger |
| [COMPLETION-AUDIT](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/COMPLETION-AUDIT.md) | Master C0–C7 completion audit |
| [ADRs](https://github.com/melodee-project/melodee/blob/main/design/ADR/README.md) | Decisions and rationale |
| [OpenAPI provenance](https://github.com/melodee-project/melodee/blob/main/cli/contracts/openapi/README.md) | Pinned artifact, digest and refresh policy |
| [API contract summary](https://github.com/melodee-project/melodee/blob/main/cli/contracts/api-v1.observed.md) | Operations, authentication boundary, wire conventions |
| [Legacy schema-1 dossier](https://github.com/melodee-project/melodee/blob/main/cli/design/evidence/LEGACY-SCHEMA-1.md) | Redacted observed export format |
| [Agent instructions](https://github.com/melodee-project/melodee/blob/main/cli/AGENTS.md) | Repository rules and completion gate |

## Project relationships

- [melodee-api](https://github.com/melodee-project/melodee/tree/main/api) — sole authority for canonical identity, authorized operations, MQL and the native API.
- `melodee-admin-ui` — administrative and editorial UI.
- `melodee-auth-ui` — separate account/authentication UI.
- `melodee-android-app` and `meloamp` — existing listening clients.

See [LICENSE](https://github.com/melodee-project/melodee/blob/main/cli/LICENSE). This client follows the upstream API's MIT license direction; the repository owner confirms publication policy before release.
