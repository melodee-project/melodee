# Independent-audit corrective implementation evidence

This directory records the corrective implementation produced after the two
independent acceptance reviews (Gemini 4 Neon and Kimi K3.1 Pro) reopened 39 of
the 102 consolidated actions and raised seven additional findings.

**This is implementation evidence, not another acceptance review.** It describes
an uncommitted working tree on `work/audit-remediation-102` based on HEAD
`b076066369f0b1e8b96271b34c5fd0ea03663d49`. No branch, commit, tag, push, merge,
publication or release was created. Nothing here is production-qualified.

## Exact source identity

The tested source is the working tree, not HEAD. The complete machine-readable
identity (component digests, OpenAPI digest, migration and lock hashes,
toolchain and gate results) is in
`WORKING-TREE-CANDIDATE-MANIFEST.json`. At capture time:

- Product `VERSION`: `1.0.0`; API `VERSION`: `1.1.0`.
- OpenAPI `1.1.0`, SHA-256
  `f31cca80be3f71950c34aebee84e56a4e1c41da9fdbc6e78b87e300af58ba28d`.
- 105 modified tracked files and the untracked source/test files listed in the
  manifest.
- The working tree is dirty by design; strict clean-source release gates must be
  run by the owner after committing.

## Corrective scope

The 39 reopened actions and seven new findings are tracked in
`CORRECTIVE-ACTION-REGISTER.json` / `.csv`. The dominant corrections are:

- Descriptor-relative no-follow storage access for every media, artwork,
  passkey and probe read, plus platform-correct `O_NOFOLLOW` and inbound parent
  traversal.
- Separation of physical byte identity from canonical Track identity, with
  reviewed shared-byte Tracks and reference-aware reclamation/moves.
- Transactional fencing of exact-byte membership and preservation of successful
  grace-window completion.
- Atomic one-time credential finalization for recovery, device, magic link,
  passkey and invitation flows.
- Retired-contact exclusion and a transactional last-usable-path invariant.
- Middleware capability gating before body extraction, an OpenAPI-derived
  behavioral authorization matrix, interactive-only account/storage
  administration, scope-intersected principal capabilities, and central
  recent-authentication enforcement for destructive operations.
- Cookie-refresh CSRF, private playlist-artwork authorization, bounded
  anonymous admission with trusted-proxy support, atomic device attempt budgets,
  and bounded/JWKS single-flight refresh.
- Fresh-EventSource SSE reconnection with terminal handling.
- Contract-compatible request restoration, documented search continuation and
  session response, and a MINOR contract bump with regenerated consumers.
- Unified provenance hashing, production HSTS inheritance, credential-safe
  request correlation, single mail telemetry, and compile-time exclusion of test
  credentials from release artifacts.

## Verification actually executed

| Check | Result |
|---|---|
| API full pre-commit gate (`do-prechecks.py`, disposable PostgreSQL) | **PASS**, 35/35 checks (final run) |
| Admin UI gate (`npm run gate`) | **PASS** |
| Auth UI gate (`npm run gate`) | **PASS** |
| CLI gate (`do-prechecks.py`) | **PASS**, 17/17 checks |
| Root distribution tests (`python3 -m unittest discover -s tests`) | **PASS**, 47 tests |
| Edge routing against real nginx 1.29.2 (container) | **PASS**, 9 tests |
| Live `systemd-creds` round-trip/preflight | **PASS**, 2 ignored-by-default tests |
| Disposable PostgreSQL + storage backup/restore | **PASS** |
| Full live CLI harness (clean export, real API/DB) | **PASS**, 45/45 checks |
| Packaged CLI container vs real disposable API | **PASS** (status/contract/read/scope denial/automation-only login) |
| Composed candidate first run (fresh DB/storage, browser, passkey) | **PASS**, 40/40 checks |
| Real-browser a11y audit | **PASS**, 27/27, zero serious/critical axe findings |
| Real-browser boundary journeys | **PASS**, 27/27, storage failure and recovery |
| Real-browser SSE reconnect + refresh replay | **PASS**, 11/11 (composed r8) |
| Two-app refresh (Admin+Auth), Web Locks on/off | **PASS**, 6/6 each (composed r9) |
| Streaming export 200K/550K + disconnect/DB failure | **PASS** (see r3-composed/STREAMING-EXPORT-QUALIFICATION.md) |
| Lost refresh response, Web Locks on/off | **PASS**, 8/8 each |
| Lost-response replay at persistence layer | **PASS**, family revoked, no second grant |
| Coherent backup + fresh restore | **PASS**, listener state/media/artwork/identity match |
| Website production build + output verification | **PASS**, 23 routes, API 1.1.0 |
| Root distribution gate (`python3 scripts/do-prechecks.py`) | **PASS** |
| `make contracts-check`, `scripts/versions.py check`, `scripts/security-route.py check` | **PASS** |

The API gate log recorded `RESULT: PASS` with zero failures, skips or warnings.
Deterministic suites do not prove real media, NAS semantics, external providers,
hosted CI, production restore or sustained scale; those remain qualification
gaps listed in `EXTERNAL-BLOCKERS.md` and `PRODUCT-QUALIFICATION.md`.

## Layout

- `CORRECTIVE-ACTION-REGISTER.*` — 102 original actions plus 7 new findings,
  preserving both reviewers' historical classifications alongside the current
  implementation classification.
- `CORRECTIVE-IMPLEMENTATION-REPORT.md` — per-action root cause and correction.
- `REGRESSION-TEST-MATRIX.md` — defect → regression test → command mapping.
- `SECURITY-VERIFICATION.md`, `DATA-INTEGRITY-VERIFICATION.md`,
  `CONTRACT-COMPATIBILITY.md` — domain evidence.
- `PRODUCT-QUALIFICATION.md`, `PERFORMANCE-QUALIFICATION.md` — what was and was
  not qualified.
- `EXTERNAL-BLOCKERS.md`, `OWNER-DECISIONS.md` — remaining external or owner
  decisions.
- `INDEPENDENT-REVIEW-HANDOFF.md` — reproduction instructions for reviewers.
- `FINAL-IMPLEMENTATION-REPORT.md` — owner-facing summary.
