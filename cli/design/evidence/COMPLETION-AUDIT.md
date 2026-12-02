# melodee-cli master completion audit — native API 1.0.0

**Date:** 2026-11-30
**Scope:** `melodee-cli` only. No sibling repository was modified. No commit,
push, tag, publish, release or deploy was performed by this agent.
**Verdict:** the authorized, independently executable CLI implementation is
complete across C0–C7 and verified against the official `melodee-api` **v1.0.0**
baseline. Publication and several external qualifications remain pending and are
listed explicitly. This is not a production-readiness claim.

## Baseline provenance

| Item | Value |
|---|---|
| Upstream repository | `melodee-project/melodee-api` |
| Release tag | `v1.0.0` (annotated tag object `ab66dfc2bdca2853353b6f503bdf4b35292b71a7`) |
| Commit | `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| Source development revision | `99148fd3fb5b76ea63e3c65ad60fe618e7037148` |
| Artifact | `openapi/v1/openapi.json` |
| OpenAPI / contract | 3.1.0 / `1.0.0` |
| URL major | `1` |
| SHA-256 | `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| Bytes | 438,851 |
| Surface | 159 paths / 183 operations / 76 administrative / 214 schemas |

The artifact was acquired with `git show v1.0.0^{}:openapi/v1/openapi.json` and
vendored byte-for-byte. The previous development-era 1.6.2 pin is history; the
transition is a single reviewed re-pin, not a highest-version selection or
open-ended downgrade bypass. See
[CONTRACT-AUDIT-1.0.0](CONTRACT-AUDIT-1.0.0.md) and
[OPENAPI-1.6.2-TO-1.0.0](OPENAPI-1.6.2-TO-1.0.0.md).

## C0–C7 coverage

| Packet | Implementation | Automated verification | Real-world qualification |
|---|---|---|---|
| C0 foundation | Rust native binary, lockfile, gate, docs, ADRs, release metadata | Full gate incl. licences/bans/sources/advisories | n/a |
| C1 config/transport | Profiles, overrides, safest transport, doctor, completion, bounded output | Unit/mock tests | Live harness |
| C2A local drafts | Static/concert drafts, legacy structural inspection | Dedicated tests | Local synthetic fixtures |
| C2B schema-1 | Read-only manifest/checksum/count/schema/evidence verification | 11 tests | Historical archive read-only |
| C3 client | Pinned 1.0.0, typed client, search/browse/artwork/favorites | C3/C5 mock tests + unit | Exact v1.0.0 disposable API |
| C4 auth | Device automation + magic-link interactive session, encryption, refresh/logout, account security | Unit + live | Disposable API + loopback SMTP |
| C5 listener state | MQL, playlists, ratings/dislikes/preferences/genres/autoplay, history/stats, portability, shares, notifications | 14 C5 mock tests + unit | Disposable API, synthetic state only |
| C6 admin | All 76 operations, generated matrix, accounts/inventories/metrics/notifications | 17 C6 mock tests + C5 mock | Disposable API |
| C7 distribution | CalVer, deterministic source/binary archives, checksums, completions, CI, docs, signing prep | Version + packaging checks | x86_64 executed; ARM64 runtime external |

## Command and operation coverage

- Every one of the **76** administrative operations has a named command path in
  `melodee admin coverage`; the generic `admin api` is a typed dispatch fallback,
  not the primary access path. The matrix is [C6-COVERAGE](../C6-COVERAGE.md).
- C5 command groups: `mql`, `playlist`, `listener`, `playback`, `history`,
  `state`, `share`, `notification`; C4 account security: `auth sessions`,
  `identities`, `passkeys`, `automation`, `compatibility`.
- Browser-owned operations are documented and not forced into the CLI: WebAuthn
  registration/assertion ceremonies, Google browser callbacks, device approval,
  contact verification, recovery and installation UI. The CLI's supported
  interactive alternative is the native magic-link session.
- The device grant is a scoped 30-day **automation** credential and is not
  refreshable. The separately published native interactive session uses
  `rotateAtMillis`, one refresh and one bounded 401 retry. The CLI never
  refreshes an automation credential.
- The 1.0.0 transport requires an interactive session for MQL/playlists/listener
  state/portability/history/shares/notifications/account security; the CLI
  surfaces `INTERACTIVE_SESSION_REQUIRED` rather than bypassing it. This is the
  actual authorization contract, not a CLI gap.

## Readiness boundary

`/healthz` is liveness. The 1.0.0 OpenAPI artifact publishes no readiness
operation (`/readyz` exists server-side but is not a published client route), so
the CLI never invents it: `status`/`doctor` report liveness, contract and
authenticated capabilities, and explicitly keep `readiness_verified: false`.
Database/writable-volume readiness remains an API deployment/operator check.

## CalVer

Application version **2026.11.0-rc.1** (truthful 2026-11 release candidate; no
future date). `VERSION`, `Cargo.toml`, `Cargo.lock` and
`release/metadata.json` agree. `melodee --version` and `melodee version -o json`
report the CLI CalVer and the separately supported API contract
`>=1.0.0 <2.0.0`. `scripts/release-version.py --check` enforces this.

## Security and credential-store behavior

- Linux user-scoped `systemd-creds` 256+ only; private 0700 directory, 0600
  ciphertext, no plaintext fallback, profile/server binding, schema 2 metadata.
- Two credential families distinguished; device automation is not refreshed;
  interactive sessions rotate and are stored after successful rotation.
- One-time share/automation/compatibility secrets are written only to private
  `--out` files and never printed; share tokens are read from private
  `--token-file` files. Tokens never appear in arguments, config, stdout, logs or
  URLs produced by the CLI.
- No TLS bypass; no bearer to non-loopback HTTP; no redirects; bounded bodies and
  timeouts; errors preserve server code/status/request id.
- Preview never mutates; apply requires explicit `--yes` and the current revision;
  destructive operations confirm before any request; no real historical archive
  is applied.
- Dependency policy passes licences/bans/sources/advisories; release artifacts are
  checksummed and unsigned (signing prepared, not performed).

## Verification (literal verdicts)

- Complete gate: **17/17 checks PASS, 0 failed, 0 skipped, 0 compiler warnings**;
  `RESULT: PASS`. Literal output is in [VERIFICATION](VERIFICATION.md).
- Fast tests: **142 passed, 0 failed, 1 ignored** across nine targets. The ignored
  OS-store test is exercised by the live harness; nothing is skipped or weakened.
- Disposable live suite against the exact `v1.0.0` tag: **45/45 checks PASS**
  (C3/system, C4 device + magic-link, C5, C6, account security, negatives).
  Report: [C3-LIVE-REPORT.json](C3-LIVE-REPORT.json).
- Packaging: deterministic x86_64 binary/source archives built twice with equal
  binary digests; `--check` verifies checksums/contents; the packaged binary was
  executed.
- Performance: 600,000 streamed CSV rows in ~1.06 s at 15,832–15,912 KiB peak
  child RSS; startup 0.0043–0.0051 s.

Implementation, automated verification and real-world qualification are reported
separately; mock success is not real-service proof.

## Performance

Representative bounded CSV export resources are recorded in
[C6-PERF.json](C6-PERF.json) (600,000 streamed rows, ~1.06 s, ~15.8 MiB peak
child RSS). Streaming is preserved for
server CSV, job SSE, user-state export and public shared media; no unnecessary
whole-response buffering is introduced. Large playlist/user-state inputs are
bounded and streamed where the contract permits.

## Packaging and platform qualification

- Deterministic source and binary archives with SHA-256, five shell completions,
  install/upgrade/rollback docs, CI verification and signing preparation.
- Linux x86_64: built, packaged, checksum-verified and executed on the owner host.
- Linux ARM64: packaging/cross-build support prepared; **no ARM64 hardware or
  runtime is available in this session**, so it is not runtime-qualified. The
  exact procedure and limitation are recorded in [C7-RELEASE](C7-RELEASE.md).
- macOS/Windows/musl: not advertised.
- Nothing is published or signed.

## Remaining genuine external blockers

1. ARM64 real-hardware runtime qualification.
2. Real browser Auth UI approval/device matrix and independent S3-05 security
   review.
3. Real-scale NAS/container/provider/review-queue and real SMTP/Telegram/named
   compatibility-client qualification.
4. Real historical import (upstream S6-04) and production cutover (S6-05), both on
   HOLD upstream. The CLI never applies the owner's real archive.
5. Signing keys/identity and publication channels; no tag/push/publish/deploy is
   authorized or performed.
6. macOS/Windows credential storage and support are not implemented; Linux-first
   scope is complete.

## Repository state

All changes are confined to `melodee-cli`, uncommitted for owner/repository-server
review. No sibling repository, production service, database or media volume was
modified. No commit, push, tag, publication, deployment or real-user-state apply
was performed.
