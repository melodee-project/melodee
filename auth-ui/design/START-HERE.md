> **Execution note (2026-11-30):** this starter goal was executed. Current
> implementation, verification and external-qualification status is in
> [`STATUS.md`](STATUS.md), [`ACCEPTANCE.md`](ACCEPTANCE.md) and
> [`evidence/MASTER-COMPLETION-AUDIT.md`](evidence/MASTER-COMPLETION-AUDIT.md).
> The API baseline is now contract `1.0.1` (independent-review remediation
> candidate, revision `0267c458…`; no `v1.0.1` tag). See [`STATUS.md`](STATUS.md).

# Start here — first DeepSeek harness goal

This goal assumes the owner explicitly authorizes development in **melodee-auth-ui**. Existing source is intentional: the earlier API work implemented a narrow browser proof of concept in this sibling repo. Do not recreate it. Do not interpret this starter as permission to modify the API/CLI or deploy to production.

## Goal

Complete and verify A0–A3 in `design/IMPLEMENTATION.md`: transform the committed proof of concept into a maintainable, secure, independently deployable Melodee Auth UI and prove genuine browser-to-CLI authentication against the real current API. Close every internally actionable acceptance case AC-01–AC-30. Stop only at a genuine external dependency or owner authorization boundary; continue independent work even if one dependency blocks a case. Do not claim completion without evidence.

## Inputs and constraints

Read `AGENTS.md`, all design docs/ADRs and upstream API design/ADR-0010, current OpenAPI and CLI C4 evidence. Inspect `git status`, HEAD and package lock. Current observed baseline Auth UI `b5ba2d28…`, API `185adb679…` contract 1.6.0, CLI evidence 1.5.4; re-resolve actual current commits and contract before implementation. Preserve existing code and owner edits. No new auth server or database. API owns identity/grants and access control. Same-origin secure cookies, no secret persistence, no auto-consumption or auto-approval. No production data, credentials, public exposure, deployment, or unauthorized sibling edits. Use official logo if available; otherwise neutral branded text, mark asset dependency. Do not assume a license from another repo.

## Required work

1. Run and document existing baseline. Pin/generate actual upstream types and review incomplete schemas, reconcile README/contract differences. Add strict TS, React Router v7, maintainable layout and fast reproducible gate; preserve locked compatible dependency set where practical.
2. Address all P0 issues in `design/evidence/BASELINE-REVIEW.md` with regression tests, particularly auto-confirm, mutable device code after consent, stale lookup/consent, accurate sign-out and actual deployment security. Implement magic-link, explicit consent, denial, expiry, recent-auth and safe continuation against verified contract. No browser session bearer storage or direct grant injection.
3. Implement independent static/OCI serving candidate, actual route precedence and headers, HTTPS test front door; verify no cache/referrer/log leakage. Document development and operator setup. No deployment to owner's server.
4. Build clean real API and CLI from verified commits; disposable PostgreSQL and SMTP capture; real browser with Playwright opens CLI-provided verification URI, requests/opens email, explicitly confirms, enters/reviews code and approves; CLI obtains its credential through normal polling and supported encrypted store. Exercise denial, expired code, permission boundary and remote logout/revocation. Use supported account bootstrap in isolated environment only; no preauthorized browser cookie, curl approval or seeded session shortcut. Fast tests separate from integration.
5. Run every gate, record commands, exact versions, results/durations, redacted evidence and acceptance matrix. Fix implementation failures or record reproducible external blockers with owner action and continue unrelated work. Update `design/STATUS.md`, user docs and root README. Leave a coherent reviewable working tree; report changes and test evidence. Do not push/deploy unless explicitly asked.

## Definition of done

A0–A3 verified with all applicable AC-01–AC-30 passing, including actual browser sign-in/consent and CLI credential lifecycle; any unavailable host/provider/tool explicitly recorded and dependent claims withheld. Independent security review and A4–A10 remain later work. A passing mock/production build is not real-browser qualification. Report: completed work, evidence table, remaining gaps, API/CLI handoff requests, and next packet. Do not change the accepted architecture to make tests green.
