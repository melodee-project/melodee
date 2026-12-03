# Coding-agent handoff

> **Current state (2026-12-01):** the native contract is re-pinned to the
> `melodee-api` **1.0.1** remediation candidate from the consolidated tree (no
> release tag; the previous `v1.0.0` baseline was never published). It has 174 paths /
> 199 operations / 89 administrative / 245 schemas; SHA-256
> `ac886a26…a8b`. C0–C7 are implemented in the CLI:
> catalog/favorites/artwork, device automation login with encrypted storage, a
> separate native magic-link interactive session with rotation, MQL, playlists,
> listener state, history, user-state portability, sharing, notifications, account
> security, all 89 administrative operations, and deterministic CalVer Linux
> packaging. C5/C6 were exercised by the disposable live suite against the
> `v1.0.0` baseline; `1.0.1` differs only in public-share cursors, the bounded
> playback window and a playlist `discNumber` field, so re-qualification against
> the `1.0.1` candidate commit is pending. C7 x86_64 is
> packaged and executed, ARM64 runtime/signing/publication remain external.
> Browser Auth UI, real-scale NAS/provider/review queues, real historical import
> and production cutover remain external qualification. Nothing was published.

Continue autonomously against this repository within the authorization
boundaries. Do not modify `melodee-api`, commit, push, tag, publish, deploy or
touch production.

## Ground truth

- **API baseline:** `1.0.1` remediation candidate from the consolidated tree
  (no release tag yet); artifact
  `openapi/v1/openapi.json`, SHA-256
  `ac886a264ca030062ed611ebb6aa88ae04eeb70ac8fcb2f64b6ca1df9abf9a8b`.
  Re-vendor it with `python3 scripts/contracts.py` after the contract change
  lands; `scripts/contracts.py check` verifies byte equality. The previous baseline was tag `v1.0.0` = commit
  `f77dba9e…`, SHA-256 `98abbf13…2f34`; it was prepared but never published.
- **Versioning:** CLI CalVer `YYYY.M.PATCH` (`VERSION` /
  `release/metadata.json`), independent of API contract `1.0.1`. No Downgrade
  bypass and no highest-version selection.
- **Credential families:** device grant = scoped 30-day automation credential,
  not refreshable. Magic-link/bootstrap = native interactive session, rotated
  before `rotateAtMillis`, one bounded retry after 401. Both stored only in Linux
  `systemd-creds`; no plaintext fallback. One-time share/automation/
  compatibility secrets go only to private `--out` files.
- **Authorization boundary:** the 1.0.1 transport permits automation credentials
  only for catalog/favorite/playback/admin routes. MQL, playlists, listener
  preferences/ratings/dislikes, user state, history, shares, notifications,
  account security and credential management require an interactive session.
  Surface `INTERACTIVE_SESSION_REQUIRED`; never bypass.
- **No invented semantics:** MQL/identity/authorization/persistence are server
  owned. Playlist entries are occurrence ids. Preview never mutates.

## Verification commands

```bash
cargo fmt --all
python3 scripts/do-prechecks.py          # complete unfiltered gate
python3 scripts/c3/live.py               # exact 1.0.1 candidate disposable real API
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
