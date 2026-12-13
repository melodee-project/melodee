# Coding-agent handoff

> **Current state (2026-12-12):** the native contract is pinned to the
> `melodee-api` **1.7.0** feature candidate from the consolidated tree (no
> release tag; the previous `v1.0.0` baseline was never published). It has 234 paths /
> 287 operations / 126 administrative / 363 schemas; SHA-256
> `f7e61d55…c589156e`. C0–C7 are implemented in the CLI:
> catalog/favorites/artwork, device automation login with encrypted storage, a
> separate native magic-link interactive session with rotation, MQL, playlists,
> listener state, history, user-state portability, sharing, notifications, account
> security, all 126 administrative operations (including Artist merge preview and
> the one-way audited merge), and deterministic CalVer Linux packaging. The
> recorded live suite exercised C5/C6 against the `v1.0.0` baseline; re-qualification
> against the `1.7.0` pin is pending. Distribution `1.7.0` images are published
> with the digests in `../../versions.lock.json`; native CLI archives are not
> published or signed. C7 x86_64 is packaged and executed, ARM64 runtime and
> archive signing remain external. Browser Auth UI, real-scale
> NAS/provider/review queues, real historical import and production cutover remain
> external qualification.

Continue autonomously against this repository within the authorization
boundaries. Do not modify `melodee-api`, commit, push, tag, publish, deploy or
touch production.

## Ground truth

- **API baseline:** `1.7.0` feature candidate from the consolidated tree
  (no release tag yet); artifact
  `openapi/v1/openapi.json`, SHA-256
  `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`.
  Re-vendor and regenerate with `make contracts-generate` from the repository
  root; `make contracts-check` verifies byte equality and generated drift. The
  previous baseline was tag `v1.0.0`, which was prepared but never published.
- **Versioning:** CLI CalVer `YYYY.M.PATCH` (`VERSION` /
  `release/metadata.json`), independent of API contract `1.7.0`. No downgrade
  bypass and no highest-version selection.
- **Credential families:** device grant = scoped 30-day automation credential,
  not refreshable. Magic-link/bootstrap = native interactive session, rotated
  before `rotateAtMillis`, one bounded retry after 401. Both stored only in Linux
  `systemd-creds`; no plaintext fallback. One-time share/automation/
  compatibility secrets go only to private `--out` files.
- **Authorization boundary:** the 1.7.0 transport permits automation credentials
  on catalog/favorite/playback-report, reporting, operations, provider,
  catalog-administration and listener routes; listener scopes cover the owning
  account's MQL, playlists, preferences/ratings/dislikes, user state, history,
  shares and notifications. Account, storage, report-snapshot creation, review
  bulk-delete, authentication-mail, account-security and credential management
  require an interactive session. Surface `INTERACTIVE_SESSION_REQUIRED`; never
  bypass.
- **No invented semantics:** MQL/identity/authorization/persistence are server
  owned. Playlist entries are occurrence ids. Preview never mutates.

## Verification commands

```bash
cargo fmt --all
python3 scripts/do-prechecks.py          # complete unfiltered gate
python3 scripts/c3/live.py               # pinned 1.7.0 artifact, disposable real API
python3 scripts/c3/live.py --skip-upstream
SOURCE_DATE_EPOCH=0 ./scripts/package-release.sh
./scripts/package-release.sh --check
python3 scripts/release-version.py --check
```

The live harness requires `ffmpeg`, `ffprobe`, `fpcalc`, PostgreSQL server
binaries, `git`, Cargo registry cache and a loopback SMTP sink (built in). It
never uses production. A missing prerequisite is a failure, not a skip.

## Remaining external work

1. ARM64 runtime qualification on real ARM64 Linux hardware (cross-packaging is
   prepared; a cross-build is not a runtime claim).
2. Real browser Auth UI approval/device matrix, independent security review.
3. Real-scale NAS/provider/review queues, real SMTP/Telegram providers, named
   compatibility clients.
4. Real historical import (S6-04) and production cutover (S6-05) remain on HOLD
   upstream; never apply the owner's real archive.
5. Publication/signing requires explicit owner authorization, the actual release
   date and a real key; do not tag/push/publish.

After changes: targeted tests, docs/ledger/changelog, full gate against the exact
final candidate, and hand off to the authorized repository server. Do not create
commits yourself.
