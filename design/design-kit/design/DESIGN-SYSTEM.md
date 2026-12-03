# Melodee Operations design system

Version 1.0.0 · Visual and interaction specification

## 1. Direction and invariants

Melodee is a music library administration application, not a consumer streaming client and not a generic cloud dashboard. Design around high-density editorial and operational work at hundreds of thousands of canonical Tracks. Keep a restrained, professional interface: pale neutral work surfaces or deep graphite/navy dark surfaces, a single indigo action accent, thin borders, compact cards, informative tables and clear status text. The supplied brand mark is the only multicolor identity treatment. Album art is context; avoid wallpaper, decorative gradients, glass effects, giant hero regions, oversized tiles, and excessive chart decoration. Do not substitute a new theme or a component-library default look.

The primary mental model is **Track first**. Artists and Releases are catalog identities/context, not competing copies of the same recording. Preserve canonical Track identity and favorites across Release memberships. Virtual Releases refer to existing canonical Tracks, not duplicate files. Inbound sources, physical assets and storage volumes are separate from canonical identities. Present exceptional live recordings with their explicit titles; never merge recordings merely because titles match.

## 2. Foundations

`styles/tokens.css` is the source of truth. `tokens.json` mirrors its resolved values for automation; the production theme bridge should expose these semantics via Mantine and CSS custom properties, not scatter hex values through feature code. For the screenshots, CSS and HTML are normative for arrangement; text/numeric fixtures are illustrative.

### Typography

| Role | Size | Weight | Line height / usage |
|---|---:|---:|---|
| Page title | 28 px | 750 | 1.18, one clear H1, -0.7 px tracking |
| Panel title | 16 px | 700 | 1.45, icon optional, text first |
| Detail hero | 20 px | 700 | Entity names only |
| KPI number | 26 px | 750 | Tabular figures, compact, unit included |
| Body and section title | 14 px | 400 / 650 | 1.45 |
| Table cells, forms, buttons, navigation | 13 px | 400 / 550–650 | 1.45 |
| Secondary/caption | 12 px | 400–650 | Meaningful context, no tiny essential labels |
| Table header / compact metadata | 11 px | 600–700 | Avoid below 11 px; accessible scale at zoom |
| Identifier and path | 13 px | 400 | Monospace, selectable, wraps long values |

UI stack: Inter, -apple-system, BlinkMacSystemFont, Segoe UI, sans-serif. Mono: JetBrains Mono, SFMono-Regular, Consolas, monospace. In production prefer self-hosted approved font assets where available; do not depend on remote CDN fonts. Tabular numerals for sizes, times, progress, counts, and rates. Font fallback can cause minor differences in screenshots. Maintain usable reflow at browser zoom 200%.

### Color roles

| Role | Light | Dark |
|---|---|---|
| Canvas | #F8F9FC | #11131E |
| Sidebar | #F3F5F9 | #151824 |
| Surface | #FFFFFF | #191D2A |
| Alternate surface | #F7F8FB | #1E2231 |
| Selected row | #EEECFF | #29254D |
| Primary / button | #4338CA | #6355E9 |
| Primary text link | #3730A3 | #C0B7FF |
| Body text | #171B2B | #F1F3FA |
| Secondary text | #505A70 | #B4BED2 |
| Subtle text | #657086 | #98A5BD |
| Border | #DCE1EB | #343B4E |
| Control border | #A4AEC1 | #66728B |
| Success text / background | #147D38 / #E4F6E9 | #78E4A0 / #173B2A |
| Warning text / background | #945000 / #FFF0D5 | #FFD17A / #49371B |
| Danger text / background | #B4232E / #FDE9EB | #FF9CA4 / #4A2630 |
| Info text / background | #2559B5 / #E9F0FF | #A5C4FF / #253957 |

Use status colors exclusively for meaning. Do not assign arbitrary color to decorative statistics. State text is mandatory: a colored dot is supplemental. `Running` is info, `Completed`, `Available`, `Healthy`, `Verified` success, `Pending`, `Open`, `Partial`, `Paused` warning, `Failed`, `Unavailable`, `Quarantined` danger, `Queued`, `Disabled`, `Retired`, `Cancelled`, `Revoked` neutral. Map actual server states explicitly; unknown states render neutral with the actual value and an explanatory tooltip, not an inferred status. Use design-system contrast tests for the actual rendered controls, including hover and focus; WCAG 2.2 AA is the production target. Never rely on disabled color alone to convey a permission constraint.

### Space, radius, elevation, iconography

4 px spacing base: 4, 8, 12, 16, 20, 24, 32. 24 px default page inset, 14–16 px between panels, 16 px content padding, 8 px actions gap. Controls 36 px minimum height desktop; table rows 44 px default, 36 px compact option only. Radius 6 px control, 8 px small panel/notice, 10 px card, 12 px modal, 999 px status pill. Default border 1 px; only soft shadow on cards and stronger modal shadow. Icons 18 px line style, 15 px inside controls, 22 px KPI. Use a consistent approved icon family (Tabler recommended for Mantine); choose semantic equivalents to reference icons and do not mix packs. Icon-only actions require accessible name, tooltip, 36 px target on desktop and 44 px on touch where feasible.

### Branding

Keep `brand/melodee-circular-badge-2048.webp` intact and use a 36–40 px square display box in the header; preserve aspect ratio and clear space. Name `melodee-admin-ui`; subtitle `Music Server Administration`. Use the supplied brand preview as reference, not as a cropped UI screenshot or replacement icon. Do not recolor the logo, introduce a new logo, or make rainbow gradients the app palette. Synthetic covers in `brand/fixture-cover-*.svg` are preview-only; never ship as real album data. In production missing artwork gets a neutral music glyph placeholder.

## 3. Application shell

- Desktop (>=1251 px): fixed/sticky 56 px header, 208 px left sidebar, flexible main region; content max width 2000 px. Header brand left, high-level nav in middle, environment/notifications/theme/profile right. Sidebar contains Overview, Library, Ingest / Jobs, Devices, Users & Access, API & Integrations, Storage, Reports, System, with contextual secondary links beneath active groups. Match the chosen concept's grouping and visual hierarchy. The header tab and sidebar group must agree; avoid parallel conflicting navigation state. Quick actions: Import Music (inbound browser), Device Consent (Auth UI handoff), Check API Health (system status), subject to authorization. The current actual service status/version is optional and must be verified; no invented uptime or environment.
- Main heading: page title, concise supporting description, relevant refresh/actions. Production global search is accessible by keyboard, routes to `/search?q=...`, and never masquerades as the current list's filter. Distinguish global search from local search. Use `Ctrl+K` / `Cmd+K` with accessible search dialog or focus. The preview's `All screens` link, fixture timestamp and demo footer are design-gallery conveniences, not production controls.
- Summary KPIs: three to six based on actual page data, never hardcoded metrics. Use small optional role-appropriate icon, value, caption. Metrics link to corresponding filtered view only if the filter is supported. Missing values show em dash or explicit unknown/permission-restricted state; no zero substitution.
- Split content: grid `minmax(0,1fr) 356px` inspector (400 px where needed), 14 px gap. Inspector is for selected row context, not another modal; preserve search/page state. Show selected row by tinted background plus explicit selection. Selection changes detail; link/Enter opens full record. Close or clear selection with labeled control. At narrower viewport stack or use drawer; never squeeze tables into illegibility.
- At <=1250 px reduce padding and inspector width; <=1000 px compact rail, hide redundant header tabs, three KPI columns and stack inspectors; <=600 px mobile navigation drawer, two KPI columns (one if required for labels), 12 px page insets, vertically stacked panels and forms. Wide tables scroll within a labeled region; page itself must not overflow horizontally. Keep pagination, actions, navigation and identity context reachable. Preview index serves as navigation demonstration on narrow screens; production implements a true menu drawer.
- Theme mode: system default, user preference light/dark/system persisted locally; apply before first paint to prevent flash. System follows OS change when selected. Theme never changes information hierarchy. Reduced motion honored; no animated loading loops except lightweight optional spinner. Persist only non-sensitive preferences.

## 4. Components and behavior

| Component | Contract |
|---|---|
| AppShell | Header, side nav, content, skip link, responsive drawer, active route, theme, global search, user menu |
| PageHeader | H1, description, visible timestamp if known, contextual actions; one primary action per task region |
| SearchToolbar | Labeled input, server-supported filters, reset, result count if known; distinguish current-page filters; debounce 250–350 ms, cancel obsolete reads |
| MetricCard / MetricGrid | Label, value, units, definition/coverage, state; no fabricated delta, healthy status or trend |
| Panel / SectionHeader | Surface + border, title, icon optional, actions; keep headings semantic |
| DataTable | Stable ID row keys, header scope, keyboard actions, selected row, null-safe cells, horizontal scroll container; server cursor pagination; show last known page, never imply total unless returned |
| StatusPill | Text + role color + optional dot; same mapping across all pages |
| DetailInspector | Entity summary, key/value details, contextual actions; no mutation on selection |
| KeyValueList | Labels muted, values text, path/id selectable with optional labeled copy button; null as unknown |
| Progress | Bounded 0–100 from server only; unknown as indeterminate or `—`; no computed ETA without basis |
| ChartPanel | Direct numeric axis, labeled series, table or equivalent textual values, clear coverage; no interpolated fabricated data |
| FormField | Visible label, required marker, help text, accessible error association, input type and schema constraints; no placeholder-only label |
| ConfirmationDialog | Explicit entity and consequence, reason where schema requires, destructive confirmation text for irreversible operations; Cancel left, commit right; trap focus and restore on close |
| AsyncBoundary | Skeleton aligned with final layout; error with retry read only; empty state, permission state, stale indicator, conflict resolution; no flicker on background refresh |
| Notice / Toast | Inline warning or persistent actionable error; success only after verified response; aria-live polite for success/info, assertive for blocking failure as appropriate |
| CopyControl | Copy actual non-redacted authorized value, announce success only after clipboard resolves; fallback selectable text; never log copied secret |
| ThemeToggle | Accessible system/light/dark selection; no server request |

Buttons: filled indigo is primary; secondary outlined neutral; tertiary ghost/text; danger color plus verb for destructive action. Disable during in-flight request to prevent double submission. For unavailable capability, omit unauthorized mutation controls or show a disabled action with explicit reason if important for discoverability. Never use UI disabling as security enforcement. Label by actual outcome (`Queue ingest`, `Request cancellation`, `Queue move`, `Revoke token`), not ambiguous `Submit`.

Forms: default 1-column, two columns only for short independent fields; inline validation, preserve non-secret values on errors. Do not automatically clear draft on validation failure. Schema bounds and enums come from pinned API. File selectors are real browser upload controls only for supported import/upload endpoints; inbound browsing uses server directory references, not local files. Prevent double click and stale response. Show explicit confirmation for typed phrase (not sent unless schema requires it); reason is sent only where defined. Dialog can be scrolled on short viewports; never hide action row under viewport. No auto-consume magic links, no secret in URL/storage/analytics.

## 5. Interaction and state rules

- Initial loading: render stable layout, page title, skeletons for content; controls that depend on data are disabled. Distinguish loading from empty and from failed request.
- Ready: response mapped through typed domain adapter. Preserve returned coverage/version and stale indicator. No silent unsupported filter or fake pagination totals.
- Empty: explicit no result, meaningful next step (clear filter, view inbound, or return). Genuine zero only if API reports zero.
- Read error: show actionable message, sanitized request/correlation ID if available, manual Retry. Retain last good read as stale with timestamp, never label stale as current.
- Permission: authenticated but forbidden is a 403 experience, not login loop. Show access restriction and safe return; preserve allowed widgets. 401/expired requires auth handoff. 404 is missing record with back action. 409/412 means conflict/revision mismatch: re-read, show current versus draft, no auto-overwrite. 422 validation: field errors and summary. 429: respect Retry-After and display cooldown; no mutation retries. Unknown 5xx: generic server error, explicit retry for safe GET only.
- Live jobs: SSE only on selected job when authorized and contract supports it; close on selection/route/unmount; reconnect with bounded backoff, visible disconnect state, no invented event progression. Fall back to bounded GET polling if needed. A cancellation request is not terminal cancellation until server says so.
- Mutations: disable pending control, avoid automatic retries, respect idempotency keys only if documented. On success show exact result and re-read affected views. On error keep context, never optimistic success. On timeout with unknown outcome re-fetch before reissue.
- Credentials: reveal secret only in one-time issued response; clipboard optional explicit click. Never render in sample data, URLs, logs, local/session storage, or persistent state. Remove from memory on dismissal/navigation. Revoke exact identity with confirmation. Admin UI delegates primary authentication and device consent to existing auth UI.
- Accessibility: use landmark and skip navigation, proper accessible names, aria-current, native table semantics, logical heading hierarchy, input association, focus-visible ring, keyboard focus trap/restore, screen-reader friendly status, full keyboard usability. Do not turn `<span>` fixture checkboxes into production controls; use real Mantine/native selection controls. Charts include accessible values. Check with axe and manual keyboard/zoom, not just screenshots.

## 6. Reference precedence

1. User-approved original design concept and supplied mark establish visual direction.
2. This guide and semantic tokens establish component, layout, accessibility, and interaction rules.
3. `SCREEN-SPEC.md` and the matching HTML/PNG specify screen arrangement and intended actions.
4. Current pinned OpenAPI and server implementation determine actual supported values, permissions, methods, request/response shapes and semantics. If a screen fixture disagrees with the API, honor the API, adjust the UI in the same component family, and record the discrepancy with a screenshot. Do not invent an endpoint, broaden scope, or silently reinterpret product requirements.
