# Readiness audit and acceptance matrix

> **Historical audit.** The phase results and reproduced commands below were
> recorded against the `1.0.0`/`1.0.1` era. The current pin is OpenAPI `1.7.0`,
> artifact SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`, application
> `2026.12.2` (`initial-release`, `not-published`). Counts in the command log and
> screen-coverage row are historical measurements; see `screen-coverage.md` for
> the current 76-entry/63-reference inventory.

**Outcome: PARTIALLY COMPLETE — EXTERNAL BLOCKERS.**

All independently executable implementation and verification for the authorized
scope is complete. Remaining items require an external resource, an independent
security review, or release authorization that the owner has not given. No
production change, commit, push, publication or deployment was performed.

Historical authority: OpenAPI `1.0.0`, artifact SHA-256
`98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`,
`melodee-api` commit `f77dba9ea1b85bece26cb72b19088f3f41087371`. Design
authority: Melodee Operations v1.0.0 (historical design baseline).

## Phase status (IMPLEMENTATION.md)

| Phase | Status | Evidence |
|---|---|---|
| D0 — reconciliation | Complete | Provenance, vendored artifact, generated types + runtime validators, drift gate, route/operation/capability matrix, contract gaps, deterministic fixtures |
| D1 — foundation | Complete | Theme/tokens bridge, shell/nav, auth boundary, global search, async boundaries, shared controls, overview, responsive/keyboard tests |
| D2 — catalog | Complete | Track/Artist/Release/Virtual browsing and detail, quality, review/locks, merge/split, classification, artwork, correction transfer (apply gated), real-stack editorial actions |
| D3 — operations | Complete | Inbound browse, ingest/normalize enqueue, jobs/SSE, cancel/retry, controls, schedules/run-due/retire, volumes/assets/move/quarantine; real-stack queue/SSE/move |
| D4 — admin/reporting | Complete | Reports/snapshots, accounts/capabilities/sessions, automation/compatibility credentials, providers, notifications/preferences, legacy, system; real-stack credential/account/snapshot/dry-run |
| D5 — qualification | Complete for applicable scope | Gate, unit/component, fixture e2e, real-stack integration, 500k scale, axe, responsive/theme screenshots, docs; external gates below remain |

## ACCEPTANCE.md gates

| Gate | Result | Evidence / limitation |
|---|---|---|
| Contract provenance | **PASS** | Pinned commit/blob/SHA/version; generated types; drift check; served-contract SHA comparison exercised on real stack |
| Screen coverage | **PASS** | Historical 68 references accounted; the current inventory has 76 entries (74 product/action views, 2 design-only boards), with 63 design-kit visual references. Gated actions explicit. The five DP-06/DP-07 screens and several other post-baseline screens have component/route tests; Now Playing and the account profile do not yet, and visual capture remains pending |
| Visual parity | **PASS with documented deviations** | 1440×1080 light/dark screenshots for 62 states; `visual-review.md`; no screenshots embedded as app UI |
| Responsive | **PASS** | 61 states × 3 viewports (183 checks) with 0 overflow/page errors; representative 12 routes × 5 viewports; internal table scroll; mobile drawer; stacked inspectors/forms; dialogs usable |
| Theme | **PASS** | System default, light/dark persisted, pre-paint application, OS change listener, identical state mapping, dark axe/screenshot coverage |
| Accessibility | **PASS for automated scope** | 122 route/theme axe combinations, 0 total violations (0 serious/critical); keyboard/focus/dialog/table tests; skip link; charts have tables; manual screen-reader review remains recommended |
| Data integrity | **PASS (synthetic scale)** | 500,002 Tracks, 50-row/5.3 KB cursor pages, 51 DOM rows, no full download, bounded search; details in `scale-evidence.md` |
| Authentication | **PASS for admin boundary** | Real bootstrap cookie session, single refresh, CSRF enforcement, 401→handoff, 403 distinct; no bearer storage. **Auth UI post-sign-in admin continuation is an external blocker** |
| Read errors | **PASS** | Loading/empty/403/404/409/422/429/5xx/offline/stale/partial-widget states tested; malformed payload rejects closed; bounded retries for safe reads |
| Mutation safety | **PASS** | Capability/validation, pending duplicate prevention, explicit confirmation/reasons/phrases, no mount/refresh mutation, no optimistic success, conflict re-read, server-confirmed results |
| Operational lifecycle | **PASS for disposable stack** | Enqueue + SSE, cancel/retry eligibility, control conflicts, schedule run-due/retire, verified move and quarantine semantics |
| Editorial lifecycle | **PASS for tested scope** | Locks, merge journal, split, classification revision, review rejection, alias and scoped match decision on real stack; ambiguous candidate review is represented, candidate arrays generic |
| Credentials | **PASS** | One-time disclosure only, no storage/URL/log exposure, exact revocation, exact scopes, account capability intersection |
| Reporting | **PASS** | Real API values/units/coverage/timezone, immutable snapshots, export matches response; no invented trend/zero-for-null |
| Security | **PARTIAL — external review required** | Same-origin cookie/CSRF, no XSS sinks, upload/JSON bounds, sanitized errors, secret handling; CSP/header config documented but not deployed; independent review outstanding |
| Release | **PARTIAL — not authorized** | Build/lint/typecheck/tests/docs pass; dependency/licence scan pass; no publish/deploy; real media/NAS/provider/Telegram/SMTP and browser matrix outside disposable scope |

## Reproduced commands and results

```text
npm run gate            PASS (format, lint, typecheck, contract, version, secrets,
                        licences, deps, 32 unit/component tests, build)
npx playwright test     24 passed (fixture UI, states, themes, mobile, axe smoke)
bash tests/integration/run.sh
                        16 passed + 3 scale skipped (real API/PG/volumes/SSE)
MELODEE_SCALE=1 bash tests/integration/run.sh --grep "bounded catalog|global search|seeded count"
                        3 passed (500,002 Tracks)
node tests/visual/axe-all.mjs
                        122 route/theme combinations, 0 serious/critical
node tests/visual/sweep.mjs
                        60 route/action states
node tests/visual/audit-responsive.mjs
                        0 failures (60 checks)
node tests/visual/overflow-all.mjs
                        0 failures (183 checks across 1440/768/390)
node tests/visual/capture.mjs
                        148 screenshots + manifest (62 light, 62 dark, 24 responsive)
```

The detailed outcomes are in `test-results.md`.

## Unresolved external blockers

1. **Auth UI continuation.** Resolved: the Auth UI now accepts documented
   `/admin/…` route families and follows an admin destination with a document
   navigation. Keep both allowlists in sync.
2. **Corrections import apply.** Implemented against the published `dryRun`
   query and bound to the exact reviewed document.
3. **Artwork pruning.** Implemented against the published bounded
   `keepRevisions`/`maxBytes` schemas.
4. **Quality reassessment.** Implemented as the published bounded `?limit=`
   batch; no per-Track reassessment is offered.
5. **Missing reads.** Resolved in 1.7.0: Artist GET, asset GET, merge-journal
   list/detail, owner-artwork list/detail, invitation list/cancel/re-issue and
   Track metadata/delete exist.
6. **Undocumented success bodies.** Some referenced operations still lack
   published 2xx content; five supplemental schemas derive from committed Rust
   types and are verified by integration. A contract correction is still useful.
7. **`admin_providers` mismatch.** Resolved: provider circuit routes enforce
   `admin_providers`, and the UI checks that capability.
8. **Independent security review and production qualification** remain
   outstanding and are release gates, not UI implementation tasks.
9. **Real external resources.** No real corpus/media, NAS/NFS, provider
   credentials, Telegram/SMTP delivery, passkey authenticator, or production
   database was used. Disposable synthetic qualification is recorded; external
   qualification is not.
10. **Auth UI interactive flows** (sign-in, device consent, step-up) were not
    executed end-to-end because the Auth UI is a separate application; only the
    handoff/continuation boundary was tested.
11. **Deployment headers/CSP** are documented, not verified in a deployed proxy.
12. **Browser matrix** is Chromium-only; Firefox/WebKit are unverified.

## Risks

- Authorization uses one authenticated principal read and an in-memory capability
  map; unknown capabilities are ignored and no 403 probes are made. An
  intermittent failure shows unavailable, never a grant.
- SSE progress is a snapshot stream, not history; a stale disconnect is surfaced
  and polling is bounded.
- Live-action eligibility is not in the job detail schema; a job outside the first
  inventory page disables actions rather than guessing.
- Dense tables require internal horizontal scroll at small widths; this is
  labelled and does not overflow the page.
- Third-party Mantine focus/menu behaviour must be re-verified on upgrade.
- Gated actions have no hidden runtime flag; they are explicitly disabled.

## Deliverables

- Full TypeScript/React/Vite/Router/Mantine application under `src/`.
- Vendored contract, provenance, generated types and runtime validators under
  `contracts/` and `src/api/`.
- Route/operation/capability matrix, contract gaps, screen coverage, visual
  review, scale and accessibility evidence under `design/evidence/implementation/`.
- 148 screenshots and manifest under `design/evidence/screenshots/`.
- Operator/security/auth/deployment/development docs under `docs/`.
- Deterministic fixture API, visual scripts, fixture e2e and disposable
  real-stack integration under `tests/`.

## Recommended next steps

1. Owner/upstream: publish any remaining missing success-body schemas and correct
   the documented/observed response-code drift.
2. Auth UI: the administration continuation is already implemented; keep the
   allowlists in sync.
3. Run an independent security review and production-like CSP/proxy verification.
4. Qualify against a representative real corpus, NAS and delivery/provider
   configuration in a disposable environment.
5. Add Firefox/WebKit runs and a screen-reader audit before production release.
