# Melodee Admin UI — coding-agent instructions

## Authority and boundaries

- The approved Melodee Operations design system is retained under
  `design/design-kit/`. The API is the identity, authorization, session and CSRF
  authority. The separately served Auth UI (`auth-ui/`) owns sign-in, recovery,
  device consent, recent-auth step-up and first-installation setup.
- Do not add a sign-in form, credential field, bootstrap challenge input,
  password/token storage or a second authentication implementation to this
  component. The API is `api/`; the Auth UI is `auth-ui/`.
- Read the current source, tests, design kit and `docs/authentication.md` before
  changing the authentication path. Preserve owner edits; do not commit, push,
  publish or deploy unless explicitly requested.
- Read the authoritative [ADR policy and complete index](../design/ADR/README.md)
  and the [mandatory ADR template](../design/ADR/0000-template.md) before
  implementing. This component inherits the root ADR policy without weakening it
  and keeps no ADR directory or component index: every decision it uncovers is
  recorded directly in the single flat `../design/ADR/` directory with the next
  global identifier and added to the single index. API-behaviour decisions belong
  to the canonical records that govern the API.

## Non-negotiable authentication entry

`src/app/AuthBoundary.tsx` is the only route-level authentication gate and must
wrap the entire administration layout:

- session/authorization pending: only a minimal branded loading screen;
- anonymous or expired/revoked session: immediately replace the document with
  the dedicated Auth UI — no button, shell, navigation, search, quick action or
  page data first;
- authenticated and authorized: render the administration application;
- authenticated but unauthorized: a standalone branded Access Denied page with
  no administrative navigation;
- API unavailable: a standalone branded service-unavailable page with an
  explicit retry action.

Never reintroduce an in-admin "Authentication Required" page, a shell-wrapped
handoff, a login form or an automatic retry loop. No protected page read may
start before the API has confirmed both the session and administrative
authorization. The server remains authoritative; a hidden control is not
authorization.

## Continuation and session rules

- Continuations are same-origin `/admin/…` destinations only, limited to the
  documented route families. Reject external, protocol-relative, malformed,
  traversal, fragment and non-allowlisted values.
- Preserve functional administration query state; remove tracking parameters
  (`utm_*`, ad click ids, `ref`, …), unknown keys and anything secret-looking.
- Keep the single bounded cookie refresh and API-owned HttpOnly cookie/CSRF
  contract. Never weaken origin, CSRF, TLS or server-side authorization to make a
  test pass.
- Logout, expiry and browser Back must never restore the administration shell or
  stale page data.

## Verification and documentation

- Update unit, Playwright and disposable real-stack tests with any boundary or
  continuation change. Required coverage: anonymous direct navigation/reload on
  every protected route family, no shell or protected read before authorization,
  magic-link and passkey return, non-administrator denial, expired/revoked
  session, logout/Back, API unavailable and invalid continuation.
- Keep `docs/authentication.md`, `docs/security.md`, the design-kit acceptance
  criteria and `design/evidence/` truthful. A static/mock pass is not a
  real-browser or production qualification.
- Record every user-visible Admin UI change in the root `CHANGELOG.md`
  `Unreleased` section in the same change: the Admin UI has no dedicated
  changelog, and a change missing its changelog entry is not complete.
- Run the repository gate and real-browser checks before reporting completion.
  Do not claim publication, deployment, production readiness or independent
  security review.
