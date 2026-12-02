# Real-browser session and SSE qualification (2026-12-02)

Composed stack `corrective-r8-105232` (production edge, real API/PostgreSQL,
Admin UI/Auth UI images, Chromium). The stack was disposable and synthetic.

`node /tmp/browser_r8.mjs` (harness retained in the session log; design below)
produced **11/11 passing checks**:

1. Real magic-link sign-in establishes a usable Admin UI session without a
   refresh replay.
2. Ingest job control can be paused; a queue entry can be created while paused.
3. The Admin UI job page opens while the job is queued.
4. The first EventSource request is aborted; the transport creates a fresh
   EventSource and reconnects (`aborted=1 allowed=1`).
5. Resuming the queue lets the job reach a terminal state without a page reload.
6. Cookie refresh without the CSRF header returns 403 and does not consume the
   session.
7. Two concurrent refresh requests carrying the same captured cookie/CSRF
   snapshot produce exactly one 200 and one 401 replay.
8. The family is revoked after the replay; the old cookie no longer accesses
   `/tracks` (401).

This proves the server rotation/replay behavior at the real edge and the Admin
UI SSE reconnect. It does **not** yet exercise the Admin/Auth session-protocol
metadata exchange in two live applications with Web Locks disabled, so SEC-07
remains pending that matrix; DATA-12's real-browser SSE lifecycle is covered.
