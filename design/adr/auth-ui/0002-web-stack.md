# ADR 0002 — Typed React frontend, static same-origin delivery

**State:** accepted implementation for API 1.0.0.

Preserve React, Vite, Mantine; migrate JSX incrementally to strict TypeScript and React Router v7. Use lockfile, validated compatible versions, small dependencies and generated contracts. Build static assets independently and serve behind a shared HTTPS origin; exact API/callback route precedence and actual production security headers. No production Node server or mandatory external identity proxy. Alternatives: retain plain JS (lower migration cost, weaker compile-time checks), rebuild (throws away working code), cross-origin UI (adds cookie/CORS complexity). Same-origin preferred; owner deployment specifics remain open. Validate CSP, cookie paths, deep links, tooling versions and license before release.
