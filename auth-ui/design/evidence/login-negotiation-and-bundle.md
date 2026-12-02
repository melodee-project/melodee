# Login negotiation and bundle loading (PROD-08)

Scope: local production build of `auth-ui` on the remediation branch, 2026-12-01.
These are transfer-size measurements from `vite build` plus `gzip -c`; they are
not a throttled network or user-perceived-latency qualification.

## Before

`Auth` UI shipped one eager JavaScript chunk and downloaded the published
OpenAPI document on the public sign-in path to read `info.version`.

| Artifact | Raw bytes | gzip bytes |
|---|---:|---:|
| `dist/assets/index-*.js` | 658,753 | 196,507 |
| `dist/assets/index-*.css` | 204,312 | 30,299 |
| `contracts/openapi/v1/openapi.json` (requested by login) | 440,825 | 29,346 |

## After

- Compatibility negotiation reads the public `/healthz` liveness document
  (`{"status":"ok","service":"melodee-api","version":"1.0.1"}`, 57 raw bytes) via
  `src/api/capabilities.ts`; `/api/v1/openapi.json` is still served publicly for
  clients that deliberately want the full artifact but is no longer requested by
  the sign-in page.
- Account, recovery, device and share routes are split with `React.lazy` inside
  `RouteErrorBoundary`; only the sign-in document is eager.

| Artifact | Raw bytes | gzip bytes |
|---|---:|---:|
| `dist/assets/index-*.js` (entry) | 535,562 | 164,851 |
| `dist/assets/index-*.css` | 204,600 | 30,369 |
| `/healthz` (public metadata) | 57 | ~120 with headers |

Cold `/auth/login` transfer therefore drops by about 123 KB raw / 31.7 KB gzip
of application JavaScript and by the entire 29.3 KB gzip OpenAPI document, while
the account chunks load only when their deep link is visited.

## Verification

- `src/routes/LoginPage.test.tsx` asserts `/healthz` is requested, that
  `/api/v1/openapi.json` is not requested, that no application endpoint is called
  while signing in, and that an unsupported or unreachable version produces the
  incompatible/unavailable states.
- `src/app/RouteErrorBoundary.test.tsx` covers failed chunk loads and render
  failures with an explicit reload path.
- The full `admin-ui` Playwright fixture suite (30 tests) passed with the new
  real-browser diagnostics check; the `auth-ui` component suite passed with 148
  tests.
