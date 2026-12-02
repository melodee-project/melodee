# Accessibility

Target: WCAG 2.2 AA for the rendered application. The design system's semantic
tokens are the source of colour, spacing and type values.

## Implemented

- A skip link is the first focusable element and targets `#main`. Main receives
  focus on route change with `preventScroll` so the sticky header does not cover
  the page title.
- One visible `<h1>` per page through `PageHeader`; panels use `<h2>`/`<h3>`
  heading structure. Landmarks: `header`, `nav` with accessible names, `aside`,
  `main`, `footer` regions as applicable.
- Current navigation uses `aria-current="page"`. Primary and sidebar groups share
  one active state.
- Tables use native `table`/`caption`/`th scope` semantics, stable row keys, and a
  labelled scrollable region. Selection is a real interactive row state
  (`aria-selected`) with keyboard Space/Enter; no fixture checkbox spans.
- Dialog focus is trapped by Mantine's focus trap, starts on `data-autofocus`
  (usually Cancel), and returns focus to the trigger on close. Destructive
  confirmation has explicit entity, consequence and reason/typed phrase.
- Form fields have visible labels, required markers, help text, `aria-invalid`
  and inline error association. Placeholder text is never the only label.
- Status is text plus a dot; colour is supplemental. Unknown server states quote
  the actual value and explain that it was not inferred.
- Progress uses `role="progressbar"` with bounded values; unknown progress is
  indeterminate and displays `—`.
- Charts have an accessible name and the same values in a native table.
- Toasts use a polite live region; blocking failures use `alert`/assertive
  presentation. Route changes are announced through a visually hidden polite
  region.
- Themes: system default, explicit light/dark, persisted locally, applied before
  first paint. Both schemes use the same semantic mapping and status colours.
- Reduced motion: no required animation; the only indeterminate animation is
  disabled under `prefers-reduced-motion: reduce`.
- Responsive: drawers at <=1000 px, 12 px mobile insets, stacked panels/forms,
  tables scroll inside their region, dialogs can scroll on short viewports.
- Colour contrast is inherited from the approved semantic tokens (body text,
  muted text, primary, status text/background pairs). Focus uses a 2 px
  `:focus-visible` ring with offset.

## Manual checks before release

Run with the deterministic stack and record outcomes:

1. Keyboard only: skip link, header search, theme menu, account menu, navigation
   drawer, table selection/open, inspector links, forms, dialogs, toasts.
2. Both themes at 1440×1080, 1280×800, 1024×768, 768×1024 and 390×844.
3. Browser zoom 200% at 1440 and 1024; no clipped essential content; page does not
   overflow horizontally.
4. Screen reader smoke test for landmarks, headings, table captions/headers,
   dialog title/description, error announcements and status announcements.
5. Verify focus restoration after dialogs and drawer close.
6. Run axe (Playwright) on every route in both themes; fix serious/critical
   findings or document an external blocker.

## Known limitations

- An automated axe pass and a full screen-reader audit are recorded separately;
  neither substitutes for the other.
- Mantine menus/dialogs are third-party focus-managed components; verify their
  behaviour after any Mantine upgrade.
- Dense tables intentionally scroll horizontally on narrow screens; the scroll
  region is keyboard-focusable and labelled.
- Charts are SVG with a text/table alternative, not a full data-grid experience.
