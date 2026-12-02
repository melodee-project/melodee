# Independent review package — Melodee Auth UI

This package prepares an independent security/privacy review. It is **not** an
independent approval and does not authorize release or deployment.

## Candidate identity

| Item | Value |
|---|---|
| Auth UI base commit | `de87727` plus the uncommitted A4–A10 completion diff |
| Application version | `2026.11.0-rc.0` (CalVer, release candidate) |
| Supported API contract | `>=1.0.0 <2.0.0` |
| API | tag `v1.0.0`, target `f77dba9ea1b85bece26cb72b19088f3f41087371` |
| Artifact | `openapi/v1/openapi.json`, SHA-256 `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34` |
| Runtime | static OCI image on nginx; no Node runtime |
| Hosting | same-origin HTTPS with `/api/` and compatibility paths proxied |

The reviewer should inspect `git diff de87727` and the final tree, not rely on
this summary.

## Read first

1. `AGENTS.md` — repository security and engineering rules.
2. `design/SPEC.md` — implemented architecture and boundaries.
3. `contracts/API-BASELINE.md` and `contracts/openapi/README.md` — contract and gaps.
4. `design/evidence/MASTER-COMPLETION-AUDIT.md` — A0–A10 coverage.
5. `design/evidence/SECURITY-REVIEW.md` — internal threat model (not approval).
6. `deploy/nginx/*` and `Dockerfile` — actual front door and image.
7. `docs/operations.md`, `docs/troubleshooting.md`.

## Review focus

* Cookie/session boundary: no reusable credential in JavaScript storage, URLs,
  logs or response parsing; browser/native shape separation.
* CSRF/Origin enforcement and proxy behavior, including foreign-origin refresh.
* Magic-link/recovery/contact/bootstrap/device consent: explicit action,
  one-time semantics, replay, stale-response and safe continuation.
* Passkey ceremony boundary: no client crypto, correct origin/RP handling,
  step-up, cancellation, last-path and secret handling.
* Google: state/nonce/PKCE, linked-identity-only, no email merge, GIS script/CSP
  and popup/COOP behavior, provider-error recovery.
* Automation/compatibility secrets: one-time reveal, no persistence, copy and
  loss guidance.
* CSP/headers/caching/route precedence, log redaction, container hardening and
  version/label coherence.
* Accessibility and dark/light contrast.
* Dependency and license posture, including the proprietary vendored artifact.

## Reproduce

```sh
npm ci
npm run gate
bash tests/integration/run.sh
bash scripts/verify-container.sh
```

The disposable suite needs Linux Docker, Rust, `psql`, OpenSSL and NSS
`certutil`. It publishes sanitized JSON to `design/evidence/`. Raw state is kept
only on failure under the git-ignored `tests/integration/.state/`; do not copy
tokens, codes, emails, cookies or traces into review notes.

## Explicitly not qualified

Live Google; physical/synchronized authenticators; protected-object recovery;
Android/Admin/MeloAmp/real-CLI joint qualification; production TLS/DNS/backup/
restore/outage rehearsal; owner release/deployment authorization.

## Reviewer output requested

Classify findings by severity with exact file/line and reproduction, distinguish
contract/API defects from UI defects, and state whether the candidate is approved
for the proposed release/deployment scope. The implementer must not self-approve.
