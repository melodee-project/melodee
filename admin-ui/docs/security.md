# Security model and controls

This document describes controls implemented by the administration client. The
server remains the authorization boundary. The application has not received an
independent security review.

## Authentication boundary

- No administration layout, navigation or page read is rendered until the API
  confirms the browser session and administrative authorization. The boundary
  has explicit standalone loading, redirect, access-denied, service-unavailable
  and session-expired outcomes.
- The session is one API-owned HttpOnly cookie. Exactly one bounded refresh is
  attempted on `401`; a second `401` replaces the document with the Auth UI.
- Continuations are same-origin administration paths only. Tracking and unknown
  query parameters are removed; external, malformed and non-allowlisted targets
  fall back to `/admin/`. No token, code or account value is placed in a URL.
- Administrative authorization is established by exactly one authenticated
  `GET /api/v1/auth/principal` read before any page mounts. The response's
  effective `capabilities` array is mapped in memory. Unknown capability names
  are ignored; a missing, disabled or automation-scope principal is never treated
  as an interactive administration grant. No `403`-based capability probes are
  made, and a failed read cannot be mistaken for a grant or a denial.

## Transport and session

- Same-origin only: request paths must start with `/api/` (or be `/healthz`).
  Protocol-relative, backslash and cross-origin URLs are rejected.
- `credentials: "include"`, `redirect: "error"`, `cache: "no-store"` and
  `referrerPolicy: "no-referrer"` are used for API calls. The API-owned HttpOnly
  cookie is the credential. No bearer is stored.
- Unsafe methods send the CSRF header read from `melodee_csrf`. The browser cannot
  read the HttpOnly session cookie.
- A single refresh is attempted on `401`; the refresh is protected by the Web
  Locks API so two tabs cannot race a rotating refresh credential.
- The served OpenAPI is compared by SHA-256 in System Status; a mismatch is shown
  as drift and is never auto-accepted.

## Rendering and content

- React escapes all data by default. The application does not use
  `dangerouslySetInnerHTML`, HTML injection, `eval` or dynamic code execution.
- Unknown response fields are tolerated; wrong types/missing required fields are
  rejected and rendered as a sanitized contract error. Error bodies are not
  echoed verbatim.
- Private absolute filesystem paths are not displayed. `StorageVolume.mountPath`
  is returned by the API but deliberately not rendered or copied. Only
  server-returned relative paths are shown.
- Inbound review diagnostics (`/ingest/inbound`) are read-only: no resolve,
  reject or mutation control is offered. The operation requires both
  `admin_storage` and `admin_catalog`, paths are normalized against the volume
  inbound root, absolute paths are never rendered, and entries/reviews are
  bounded per request (ADR-0093).
- The brand asset is a static, unmodified supplied image. Preview gallery assets
  and synthetic fixture covers are not shipped.

## Secrets

- Automation tokens and compatibility credentials are shown once in component
  memory. Copy is explicit and announced only after the clipboard resolves.
- A one-time secret is never placed in a URL, local/session storage, history
  state after first render, logs or analytics. Issued automation token state is
  removed from history immediately (`replaceState` via the router).
- The UI does not send a credential in a request body except the explicit issue
  endpoints, and never reads secrets from API responses in a persistent cache.

## Mutations

- Mutations require deliberate user action on a mounted form/dialog; no mutation
  runs on mount, route entry, refresh or deep link.
- Pending controls are disabled; double submission is blocked in-flight.
- Destructive/high-impact actions use explicit confirmation, with reasons where
  the contract/audit requires them and typed phrases for irreversible or
  privilege-affecting actions. Typed phrases are UI-only and are not sent unless
  the request schema defines them.
- A timeout produces an explicit unknown-outcome state and requires a re-read;
  the UI does not retry mutations automatically and never claims optimistic
  success.
- Revision conflicts re-read the server values; no blind overwrite.

## Uploads and bounds

- Catalog artwork upload accepts only `image/jpeg`, `image/png` and `image/webp`,
  1 byte–the server-configured artwork maximum (default 50 MiB), in the browser
  and again on the server. Account avatar uploads remain
  `image/jpeg`/`image/png` only (ADR-0049-C04).
- Artwork URL fetch accepts public HTTPS image URLs (or hosts in an explicitly
  configured allowlist), rejects URL credentials and private destinations, and
  disables redirects. The response is bounded to the configured artwork maximum
  (default 50 MiB) and must be JPEG/PNG.
- The File Inspector sends one selected sidecar in a single multipart request for
  a read-only parse. The API limits it to the shared 256 KiB sidecar bound, accepts
  no other file type and retains no content; the browser keeps the selected file
  only for the request and does not store the report (ADR-0099).
- Correction JSON import is bounded to 5 MiB client-side and validated for a JSON
  object with numeric `schemaVersion`. Apply is disabled (see contract gaps).
- Legacy documents are bounded to 1 MB client-side; the API applies its own
  8 MiB body limit.
- The browser never opens or selects a server filesystem path; inbound browsing
  uses server-returned relative entries.

## Deployment requirements

Serve the app under `/admin/` on the same origin as `/api/` and `/auth/`, with
HSTS, a restrictive CSP, no framing, and no cross-origin credentialed fallback.
The API and reverse proxy remain responsible for cookie `Secure`/`SameSite`,
origin checks and rate limits. See [deployment](deployment.md).

## Known residual risks

- Capability presentation comes from one authenticated principal read and is
  revalidated on focus/visibility after 30 seconds. A grant removed while the tab
  stays open is corrected on the next revalidation; the server still enforces
  every request.
- The Auth UI and Admin UI share an origin and a browser session, but they are
  independent releases. Their continuation allowlists must stay in sync; the
  automated tests cover the documented administration route families.
- Endpoints without published response schemas are validated against supplemental
  schemas derived from the committed Rust types until the contract is corrected.
- An independent security review, penetration test and production configuration
  review remain outstanding and block a production claim.
