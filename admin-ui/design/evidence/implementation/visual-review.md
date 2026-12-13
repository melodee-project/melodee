# Visual and interaction review

> **Historical baseline.** Recorded against the Melodee Operations `1.0.0`
> design kit and the 1.0.0-era implementation. The current pin is OpenAPI `1.7.0`;
> post-baseline screens (Dynamic Playlists, Now Playing, account profile, Artist
> merge/history, missing-artwork reports, Doctor, Configuration) have route tests
> but no recorded visual review yet.

Authority: Melodee Operations design system v1.0.0. The approved concept and
brand assets are retained unchanged in `design/design-kit/`; screenshots in
`design/evidence/screenshots/` are implementation captures, never app UI.

## Compared references

Both themes at 1440×1080 were compared for: overview, tracks, track detail,
artists/artist detail, releases/release detail, virtual releases, reviews/review
detail, locks, merge/split, correction transfer, inbound, jobs/job detail,
controls/schedules, storage volumes/assets/asset actions, artwork, all reports,
snapshots, accounts/account actions, devices, automation/compatibility,
provider circuits, notifications/preferences, legacy pages, system status,
appearance and auth handoff. Responsive captures cover 1280×800, 1024×768,
768×1024 and 390×844 for dashboard, Tracks, job detail, ingestion report,
accounts and merge.

## Conformance

- Semantic palette, typography scale, spacing, radii, 44 px rows, 36 px controls,
  inspector width, status colours and focus treatment come from the supplied
  tokens and component family (`src/styles/tokens.css` and `operations.css`).
- Shell: 56 px sticky header, 208 px sidebar, 24 px page inset, 14 px split gap,
  356 px inspector (400 px where used), max width 2000 px.
- Tables retain native semantics, compact header row, selected row tint, internal
  horizontal scroll and cursor footer without a fake total.
- Detail views use detail hero + key/value lists + right inspector/action stack.
- Status text is always present; the dot is supplemental. Severity/status mapping
  is centralized and unknown values remain neutral with the raw value.
- Dark mode uses the approved graphite/navy surfaces, indigo accent and the same
  status semantics; no feature-specific hex values were introduced.
- Empty/loading/permission/error/stale states reuse one component boundary so
  layout does not jump between states.

## Deliberate deviations and reasons

| Reference | Implementation | Reason |
|---|---|---|
| Seven top tabs including “Settings” | Eight high-level tabs; “Access” represents Users & Access + API & Integrations, plus a Storage tab; “System” represents settings/system | One active tab per sidebar group family and no conflicting active state; Storage is a first-class group in the design sidebar |
| Header tabs include icons | Header tabs are text-only at desktop widths | At 1280 px the icon set obscured the final tab and failed WCAG 2.5.8 target-size; sidebar retains icons and header grouping is unchanged |
| Search field always in header | Search field hides below 1320 px and becomes an icon; `Ctrl/Cmd+K` remains available | Prevented the search control from overlapping/obscuring the primary navigation |
| Auth handoff card centered without shell | Auth handoff renders the real shell with System active and a centered handoff panel | Matches the approved shell hierarchy while keeping navigation state honest |
| Illustrative KPI values and charts | Real API values, explicit `—`/unavailable states, no synthetic trend or uptime | Contract authority and acceptance rules override fixture illustrations |
| Overview alert/activity rows | Only server-returned failed jobs, failed deliveries and open circuits | No invented audit feed, latency, storage utilization or uptime |
| Fixture “Self-Hosted” environment | Environment label only when `VITE_ENVIRONMENT_LABEL` is configured | No invented environment identity |
| Preview footer/timestamp/All screens | Removed | Gallery-only controls are not production UI |
| Fixture `succeeded` label “Completed” | “Completed” with tooltip quoting `succeeded` | Approved success semantics while preserving the actual server value |
| Design-only components/states boards | Implemented as shared components and tested; no production routes | Boards are patterns, not product routes |

## Contract-driven differences

- Job detail eligibility comes from the inventory row because the snapshot lacks
  it; when unavailable, controls are disabled rather than guessed.
- Artist/asset cold deep links show id + limitation because the contract lacks
  GET operations.
- Virtual Releases is a bounded loaded-page filter, explicitly labeled.
- Correction apply, artwork pruning, and quality reassessment show disabled
  action states with exact contract evidence.
- Schedule edit exposes only `enabled` + revision, matching the published update.
- Custom charts are direct-value bars with a table alternative; no interpolation
  or invented historical series.

## Issues found and corrected during review

1. `margin:auto` on the main grid region centered short pages vertically; content
   is now top-aligned with no sticky-header overlap.
2. The primary navigation could be obscured by header search at 1280 px; search
   collapses to an icon below 1320 px and the axe target-size violation is gone.
3. Compact buttons rendered icon-only, hiding text in capability/table actions;
   `compact` now keeps the label and `iconOnly` is explicit.
4. Default `<dl>` margins created excessive gaps; reset to zero.
5. Filter count text forced horizontal page overflow at 390 px; it now wraps.
6. Auth-handoff initially omitted the approved shell; it now renders the shell
   with an anonymous user menu and honest session state.
7. Notification event labels were shown as raw dotted identifiers; they are now
   humanized consistently.

## Validation evidence

- `design/evidence/screenshots/manifest.json`: route/theme/viewport/file mapping.
- `design/evidence/implementation/accessibility-audit.json`: axe results for all
  route/theme combinations.
- `design/evidence/implementation/test-results.md`: commands and outcomes.
- `design/evidence/implementation/contract-gaps.md`: exact data/action limits.
