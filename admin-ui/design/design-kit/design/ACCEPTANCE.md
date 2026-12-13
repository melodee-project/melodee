# Acceptance and qualification checklist

A design screenshot passing rendering checks does not prove a functioning application. This checklist governs the production implementation.

## Gates

| Gate | Evidence required |
|---|---|
| Contract provenance | Pinned upstream commit, OpenAPI version/hash, generated types, drift check, actual served contract comparison |
| Screen coverage | Inventory row for all 76 entries (74 product/action views plus 2 design-only boards); 63 design-kit visual references are the historical baseline and 13 screens are post-baseline with no kit render. Each route/action state is implemented, design-only mapped, or explicitly blocked/deferred with reason and endpoint evidence |
| Visual parity | Desktop screenshots of applicable views in both themes; compare against matching reference. Same shell, typography hierarchy, token colors, layout and component family. Document justified contract-related deviations. No screenshot as app UI. |
| Responsive | 1440×1080 baseline, 1280×800, 1024×768, 768×1024, 390×844; no document horizontal overflow; tables scroll internally; dialogs usable; actual mobile menu and inspector UX |
| Theme | System default, light/dark selection, persisted preference, no flash, system changes respected, state mapping identical, no hardcoded feature colors |
| Accessibility | WCAG 2.2 AA target; automated axe in both themes plus manual keyboard, focus trap/restore, announcements, accessible names and labels, contrast, 200% zoom, reduced motion, accessible chart data |
| Data integrity | Synthetic large library with at least 500k Track identities (or documented equivalent load); no full-catalog download; bounded cursor navigation, stable identity, aborted stale searches; missing/partial coverage not treated as zero |
| Authentication boundary | A single boundary above the entire layout: pending session shows only a branded loading screen; anonymous and expired/revoked sessions are immediately replaced by the dedicated Auth UI with a validated same-origin continuation; authenticated non-administrators see a standalone Access restricted page; API failure shows a standalone retry page. Authorization comes from one authenticated `GET /api/v1/auth/principal` read with an in-memory capability map; unknown capabilities are ignored and no 403 probes are made. No shell, navigation, quick action or protected read before authorization. Magic-link and passkey sign-in return to the intended route and query. Logout/Back cannot restore the shell. Tracking parameters are removed; external, malformed and non-allowlisted continuations are rejected. No token persistence; cookie/CSRF and same-origin verification; 403 separate from 401. |
| Read errors | Test loading, empty, malformed payload, 401/403/404/409/422/429/5xx, network offline, stale response, partial widget and unavailable endpoint; bounded retries for safe reads only |
| Mutation safety | Validate request schema and allowed capability; pending controls block duplicates; no mutation on mount/refresh; explicit confirm and reason where required; timeout outcome reconciliation, server-confirmed success, accurate result |
| Operational lifecycle | Enqueue and poll/SSE, disconnect/reconnect, cancel/retry eligibility, conflicts on controls, schedule retire preserving history, verified move and quarantine semantics, safe confirmation |
| Editorial lifecycle | Ambiguous duplicate review, scoped decisions, locks, Track merge/split provenance, one-way Artist merge with explicit Release mapping and a saved report, canonical identity and memberships/favorites preserved; correction transfer dry run/apply guards, classification, genre and quality coverage |
| Credentials | One-time disclosure only, no secret in storage/logs/URL/analytics; exact token revocation; verify restricted scopes and account capability; auth consent boundary |
| Reporting | Actual API values, units, coverage/timezone, snapshot immutability, exports match server response; missing-artwork and Now Playing presence semantics; `unknownDurationTracks` kept separate from `tracksWithoutPreferredAsset`; no invented historic metrics or zero for null |
| Security | CSP and cookie/CSRF integration, XSS-safe display, no unsanitized HTML, file size/type/schema limits, no leaking private paths/secrets in diagnostics, independent security review before production |
| Release | Production build, lint/typecheck/unit/component/e2e suites, disposable real-stack tests, dependency/license scan, performance and soak evidence, user docs, known blockers; owner authorization for release/deploy |
| Diagnostics | Doctor and Configuration are read-only, require `admin_jobs`, redact secrets and never restart/update/change configuration |

## Required state matrix

For every list/detail/report/async widget: initial loading, ready, zero results, restricted permission, not found where applicable, recoverable error with retry, stale/disconnected, unavailable capability/partial coverage. For every form: valid/invalid, pending, server rejection, conflict when revision-based, success, timeout/unknown outcome. For every destructive action: cancel, confirmed pending, success, failure, double-submit prevention; correct focus handling. Each status badge must be text-readable and tested against unknown server states.

## Visual and functional evidence

Maintain `design/evidence/` or the project's chosen design evidence directory with screenshot manifest (route, theme, viewport, fixture ID, frontend SHA, API SHA, timestamp). Save approved differences and reasons. A deterministic fixture mode is test-only; production must not display fixture KPIs or demo actions. The preview gallery is reference material, not a required application route.

Visual comparison: compare shared component geometry and semantic colors, hierarchy, table structure and responsive behavior against references rather than requiring exact text rasterization across fonts/OS. A review must catch major drift, duplicate navigation, overlarge cards, clipped content, wrong selected state or color meaning. Use pixel diffs in same browser/font environment for regression, allowing separately documented dynamic masks only for actual dynamic values. Verify all screenshot links and images.

## Release classification

`COMPLETE` only for fully integrated, independently verified, authorized scope. `PARTIAL — BLOCKED` for external resources, missing operations, unsupported contract semantics, credential/provider/real media qualification, security review, or infrastructure constraints. No release-ready claim based only on a successful static preview. No fake action/test, no silently skipped requirements, no live production access by default.
