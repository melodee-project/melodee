# Melodee Operations — Design System v1.0.0

**Product:** melodee-admin-ui · **Baseline:** 2026-11-30 · **Status:** historical implementation design reference; not a deployed application.

> **Historical baseline.** This kit is the frozen Melodee Operations `1.0.0`
> visual baseline (63 references: 61 product views plus two design-only boards).
> The application now pins OpenAPI `1.7.0` (SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`) and the
> screen inventory has 76 entries (74 product/action views plus two design-only
> boards), including 13 post-baseline screens. The current contract and the
> Admin UI `docs/` govern behavior; the illustrations here do not.

This kit expands the approved Melodee administration concept into a consistent, implementation-ready screen family. The original approved concept is preserved in `references/`; the new HTML/CSS and rendered screenshots are the detailed visual implementation reference. Actual data, supported actions, authentication, and permission boundaries come from the reconciled API contract, not the illustrative data in the screens.

## Start here

1. Open **[preview/index.html](preview/index.html)** in a local browser. It is an offline gallery with links to every screen in both themes, plus PNG references. The theme switch is interactive; demonstration buttons do not issue backend requests. Alternatively serve this directory using `python3 -m http.server 8765 --bind 127.0.0.1` and visit `http://127.0.0.1:8765/preview/index.html`.
2. Read [DESIGN-SYSTEM.md](design/DESIGN-SYSTEM.md), [SCREEN-SPEC.md](design/SCREEN-SPEC.md), [IMPLEMENTATION.md](design/IMPLEMENTATION.md), and [ACCEPTANCE.md](design/ACCEPTANCE.md) in order.
3. Read [CONTRACT-BASELINE.md](contracts/CONTRACT-BASELINE.md) as history. The current committed pin is OpenAPI `1.7.0`; reconcile the historical notes against it before relying on any screen. Never guess missing endpoints or fields.
4. Use [CODING-AGENT-GOAL.md](design/CODING-AGENT-GOAL.md) to initiate implementation. Retain these design assets in the repository's `design/` hierarchy; reserve `docs/` for user documentation.

## Contents

| Path | Purpose |
|---|---|
| `references/` | Approved concept and supplied follow-up screen references (original files) |
| `brand/` | Supplied Melodee brand assets, unchanged; eight original synthetic fixture cover SVGs |
| `styles/tokens.css`, `tokens.json` | Semantic palette, typography, spacing, dimensions, radii, layout tokens for both themes |
| `styles/operations.css` | Shared reference CSS for all components and responsive layouts |
| `preview/` | 63 screen/state HTML documents plus gallery and lightweight preview-only JS |
| `mockups/light/`, `mockups/dark/` | 126 full desktop renders (1440 px wide, 1080 px viewport), plus six narrow-viewport renders |
| `design/SCREEN-SPEC.md` | Complete screen-by-screen route, operation ID, scope, state, and behavior matrix |
| `design/screen-inventory.json` | Machine-readable screen manifest |
| `design/DESIGN-SYSTEM.md` | Visual and interaction specification, component contract, accessibility |
| `design/IMPLEMENTATION.md` | Architecture, API bindings, operational safety, implementation sequencing |
| `design/ACCEPTANCE.md` | Required verification and release gates |
| `design/CODING-AGENT-GOAL.md` | Copy-ready implementation goal |
| `contracts/` | Retrieved API baseline provenance and verified operation routing map |
| `validation/` | Render results and static package checks |
| `tools/` | Regeneration scripts for design previews and PNGs |

## Scope and authority

- 63 distinct visual references: 61 product-route/action-state views (some limited or local-only), plus two design-only pattern boards. Not 63 unrelated primary navigation items. The current application inventory has 76 entries; 13 post-baseline screens (Dynamic Playlists, Now Playing, account profile, Artist merge and merge history, two missing-artwork reports, Doctor and Configuration) have no kit render yet.
- Every reference has light and dark renderings. Narrow examples cover a dashboard, Track list, and job detail in both modes.
- This is an offline visual prototype and design specification, **not React production code or a functioning admin server**. Screens contain synthetic examples and no real collection metadata, accounts, credentials, or live operations.
- Use the approved concept for overall style and the detailed kit for implementation. The contract is authoritative for what the application actually does. The coding agent must document differences rather than silently fabricate data or endpoints.
- No separate third-party font files are distributed. Use the declared font stacks; the application may bundle the approved locally available font under its appropriate license after repository review.
