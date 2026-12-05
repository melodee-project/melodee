---
id: ADR-0015
title: "Browser cookie sessions and native bearer sessions"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - auth-ui
categories:
  - authentication
  - sessions
  - browser-security
  - api-contract
summary: "The server selects browser cookie sessions or native bearer sessions from unforgeable request headers, never from a caller-supplied mode."
date_recorded: "2026-11-30"
date_proposed: null
date_accepted: "2026-11-30"
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0010
related_adrs:
  - ADR-0010
  - ADR-0017
  - ADR-0036
legacy_ids:
  - "api/0009"
  - "design/adr/api/0009-browser-session-boundary.md"
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. Original approval authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0015. Independent security review of the deployed configuration remains open as recorded."
---

# ADR 0015 — Browser cookie sessions and native bearer sessions

## 1. Context and problem statement

ADR 0004 (now [ADR-0010](0010-native-authentication.md)) established that Melodee
owns authentication and stays headless: a separately deployed Auth UI signs in,
native clients (CLI, Android, MeloAmp) hold their own credentials, and every
transport uses the same session engine.

The S3 implementation issued one response shape for interactive sign-in: an
opaque bearer token in JSON *and* `HttpOnly` session/CSRF cookies. The separate
Auth UI implementation (A4 report, `PG-01`) demonstrated the consequence: a
browser has no safe place for that bearer. Storing it in `localStorage` or
`sessionStorage` makes it readable by any XSS; keeping it only in memory loses it
on reload; and returning it in JSON at all means a script can exfiltrate a
long-lived credential. Return-once browser bearers are a defect, not a
convenience.

At the same time, native clients cannot use cookies: they need an opaque
credential to place in the platform keystore and present as
`Authorization: Bearer`.

This record is dated 2026-11-30 and refines the authentication boundary. It is a
legacy record migrated to the flat ADR repository; its original approval
authority was not preserved.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Melodee owns authentication and stays headless | [ADR-0010](0010-native-authentication.md) | One session engine serves every transport |
| A browser must never receive a script-readable long-lived credential | Recorded context in this ADR; A4 report `PG-01` | Browser responses carry cookies and no token in JSON |
| Native clients need an opaque bearer in the platform keystore | Recorded context in this ADR | Native responses carry a bearer and no cookies |
| The response shape must not be caller-selectable | Recorded decision in this ADR | Selection uses headers a page script cannot forge |
| Existing CLI code must not silently break | Recorded decision in this ADR | Native refresh keeps the `accessToken` field |
| The contract must describe both shapes unambiguously | Recorded verification in this ADR | `oneOf` with `BrowserSession` closed to additional properties (`additionalProperties: false`) |
| Deployment must preserve origin headers and same-origin serving | Recorded residual risk in this ADR | Reverse-proxy and same-origin requirements are part of the decision |
| Session lifetime semantics must remain explicit | Recorded decision in this ADR | Legacy `expiresAtMillis` is supplemented by `rotateAtMillis` and `sessionExpiresAtMillis` |

## 3. Alternatives considered

The original record states its alternatives and rejection reasons explicitly.
They are preserved here.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Single bearer shape with an `Accept`/`client` request field | One response shape; explicit client choice | A script can set those, so it reintroduces the XSS exposure | Rejected |
| Cookie-only for everyone | One session mechanism | Native clients have no cookie jar contract and cannot persist `HttpOnly` cookies securely | Rejected |
| Separate `/browser` and `/native` endpoints for every flow | Explicit routing per client family | Duplicates the route surface and invites drift; the header signal is unambiguous and testable | Rejected |
| Returning the bearer only to same-origin requests | Preserves a JSON token for same-origin use | Same-origin XSS is exactly the threat | Rejected |
| Header-selected cookie or bearer response from one shared session engine | No script-readable browser credential; native keystore unaffected; one session engine | Depends on the proxy preserving origin headers and same-origin deployment | Selected |

## 4. Decision

The server selects the response shape from request headers a page script cannot
forge, and never from a caller-supplied mode field:

| Signal | Client family | Response |
|---|---|---|
| `Origin`, `Sec-Fetch-Mode` or `Sec-Fetch-Site` present | Browser | `HttpOnly` session cookie + readable CSRF cookie; JSON body contains **no token** |
| none present | Native | Opaque bearer in JSON; **no** `Set-Cookie` |

Browsers attach `Origin` to every mutation (including same-origin `fetch`) and
`Sec-Fetch-*` to navigations. Page JavaScript cannot set or remove these headers,
so an injected script cannot ask for the native bearer shape.

Consequences for each flow:

- **Magic link, recovery, passkey discoverable sign-in, Google authorization-code
  callback, installation bootstrap** — shared session issuance helper
  (`api/src/http/api/session_issue.rs`); browser gets cookies only.
- **Google native sign-in** — the Android/MeloAmp flow uses a one-time
  installation-level nonce plus a verified Google ID token, and receives a
  bearer. The provider token is never a Melodee credential and an unlinked
  identity never creates an account.
- **Refresh** — a browser presents the `HttpOnly` cookie with no request body and
  receives rotated cookies; a native client sends `{"refreshToken":"…"}` and
  receives `accessToken`. Cookie refresh requires the configured `Origin`; it is
  a public endpoint, so CSRF double-submit does not apply but origin checking
  does.
- **Logout** — clears both cookies; native clients revoke the token explicitly.

Session `expiresAtMillis` retains its legacy meaning per endpoint and is
supplemented by unambiguous `rotateAtMillis` and `sessionExpiresAtMillis`. Native
refresh keeps `accessToken` so existing CLI code does not silently break.

The record supersedes no earlier decision. Refresh windows and rotation
semantics are defined separately in [ADR-0017](0017-session-refresh.md).

## 5. Rationale

Recorded rationale: the separate Auth UI implementation (A4 report, `PG-01`)
demonstrated that a browser has no safe place for a bearer. Storing it in
`localStorage` or `sessionStorage` makes it readable by any XSS, keeping it only
in memory loses it on reload, and returning it in JSON at all lets a script
exfiltrate a long-lived credential. Native clients, in contrast, cannot use
cookies because they have no cookie jar contract and need a credential for the
platform keystore.

Inferred from the recorded decision text: choosing the shape from headers the
page cannot forge is what makes the rule enforceable, because any caller-supplied
mode field would be settable by the same script the rule is meant to stop. A
single session engine with two response shapes keeps one authorization path while
letting each client family store its credential appropriately.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0015-C01 | The server MUST select the session response shape from unforgeable request headers and MUST NOT accept a caller-supplied mode field for that choice. | V01 |
| ADR-0015-C02 | A browser request (any of `Origin`, `Sec-Fetch-Mode`, `Sec-Fetch-Site` present) MUST receive an `HttpOnly` session cookie and a readable CSRF cookie, and the JSON body MUST contain no token. | V02 |
| ADR-0015-C03 | A native request (none of those headers present) MUST receive an opaque bearer in JSON and MUST NOT receive `Set-Cookie`. | V02 |
| ADR-0015-C04 | All interactive sign-in flows MUST issue sessions through the shared session issuance helper, and a browser MUST receive cookies only. | V03 |
| ADR-0015-C05 | Google native sign-in MUST require a one-time installation-level nonce plus a verified Google ID token; the provider token MUST NOT become a Melodee credential and an unlinked identity MUST NOT create an account. | V04 |
| ADR-0015-C06 | Browser refresh MUST require the configured `Origin`; a foreign origin MUST be rejected even though the endpoint is public. | V05 |
| ADR-0015-C07 | Browser logout MUST clear both cookies; native logout MUST revoke the token explicitly. | V04 |
| ADR-0015-C08 | `expiresAtMillis` MUST retain its legacy per-endpoint meaning and be supplemented by `rotateAtMillis` and `sessionExpiresAtMillis`; native refresh MUST keep returning `accessToken`. | V06 |
| ADR-0015-C09 | The published contract MUST describe the two shapes as an unambiguous `oneOf` with `BrowserSession` closed to additional properties (`additionalProperties: false`). | V06 |
| ADR-0015-C10 | Deployment MUST preserve `Origin` and `Sec-Fetch-*` headers and serve the API and Auth UI from the same origin; an independent security review MUST confirm the deployed configuration. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- An injected script cannot obtain a long-lived browser credential, because the
  browser response contains no token at all.
- Native clients keep a keystore-friendly bearer without a cookie contract.
- One session engine serves browsers and native clients, so authorization logic
  is not duplicated.
- The two shapes are published as an unambiguous `oneOf`, so contract consumers
  cannot silently accept a mixed shape.
- Legacy `accessToken` on native refresh preserves existing CLI behavior.

### Negative consequences and risks

- Reverse-proxy misconfiguration (for example, stripping `Origin` before the API
  sees it) would downgrade a browser to the native shape. The deployment guide
  requires preserving these headers and serving both the API and the Auth UI from
  the same origin; an independent security review must confirm the deployed
  configuration.
- The API depends on header behavior that is outside the application's control.
- Cookie refresh is a public endpoint, so origin checking carries the protection
  that CSRF double-submit normally would.
- Three session-related time fields must be kept consistent and documented.

### Compatibility and product behavior

Browser sessions and native sessions authorize the same API surface. Native
refresh keeps `accessToken` so existing CLI code does not silently break, and
legacy `expiresAtMillis` keeps its per-endpoint meaning while new fields remove
ambiguity. No client is required to adopt cookies, and browsers are not offered a
bearer. The Auth UI is the only place that handles credentials, consistent with
[ADR-0010](0010-native-authentication.md) and [ADR-0032](0032-boundary.md).

## 8. Security, privacy and data integrity

This is a browser-security decision. The central threat is cross-site scripting:
a bearer returned to a browser can be read by injected script, so the browser
shape carries no token and relies on `HttpOnly` cookies plus a readable CSRF
cookie. The response shape cannot be requested by the caller, because a
caller-supplied mode would reintroduce the same exposure. Cookie refresh checks
the configured `Origin`, which is the protection available for a public endpoint
where CSRF double-submit does not apply. Google native sign-in never converts a
provider token into a Melodee credential, and an unlinked identity never creates
an account. Sessions remain server-owned; the residual risk is deployment
misconfiguration, which requires independent security review as recorded.

## 9. Performance, memory and operational implications

No performance measurement is recorded. Operationally, the decision keeps one
session engine and adds a header-based branch, so there is no second credential
store or service to operate. The deployment requirement is the significant
operational constraint: the gateway must preserve `Origin` and `Sec-Fetch-*`
headers and serve the API and Auth UI from the same origin, or browsers are
downgraded to the native shape. Cookie expiry uses the session's absolute window
under [ADR-0017](0017-session-refresh.md). Logging must not record credentials or
complete cookie headers.

## 10. Implementation, migration and recovery

Implementation must provide the shared session issuance helper
(`api/src/http/api/session_issue.rs`), the header-based shape selection, browser
cookies without a JSON token, native bearer without `Set-Cookie`, the four flow
behaviors above, the supplementary session time fields, and the `oneOf` contract
with a closed `BrowserSession`.

Migration from the S3 single-shape behavior is a behavior change for browsers:
any client that relied on receiving a bearer in a browser response must move to
cookies. This is the authorized compatibility change in this record. Recovery
follows session revocation and re-authentication; a downgraded browser shape
caused by a proxy misconfiguration must be corrected at the proxy rather than by
weakening the API rule. This record was migrated on 2026-12-05 with its substance
unchanged; recovery of the pre-migration document is a Git operation on the
migration commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0015-C01 | Request-shape matrix with and without `Origin`/`Sec-Fetch-*`, plus a supplied mode field | Shape follows headers only; a caller-supplied mode has no effect | Recorded in the source record as covered by the API session tests; no gate transcript reproduced here |
| V02 | ADR-0015-C02, C03 | `tests/api_v1.rs` browser confirm/refresh/bootstrap/passkey and native responses | Browser responses carry no token and set cookies; native responses carry a bearer and no cookies | Recorded in the source record as proven by `tests/api_v1.rs` |
| V03 | ADR-0015-C04 | Flow review of magic link, recovery, passkey discoverable, Google authorization-code callback and bootstrap | All flows use the shared helper and issue cookies only to browsers | Recorded in the source record as covered by the API session tests |
| V04 | ADR-0015-C05, C07 | Google native sign-in with nonce and ID token; unlinked identity attempt; both logout paths | Bearer issued without converting the provider token; unlinked identity creates no account; cookies cleared or token revoked | Recorded in the source record as covered by the API session tests |
| V05 | ADR-0015-C06, C10 | Cookie refresh from a foreign `Origin`; proxy header-preservation review and independent security review | Foreign origin is rejected; deployed configuration preserves headers and same-origin serving | Partly recorded (foreign-origin rejection named in the source verification); the independent security review remains open |
| V06 | ADR-0015-C08, C09 | `tests/contract_api.rs`: `oneOf` shape check with `BrowserSession` and `additionalProperties: false`, route-table comparison in both directions, schema validation of every authentication response | Both shapes are published unambiguously; routes and schema agree; `accessToken` remains on native refresh | Recorded in the source record as proven by `tests/contract_api.rs` |

The source record states that `tests/api_v1.rs` and `tests/contract_api.rs` prove
these behaviors; those claims are preserved as recorded evidence, not
re-executed here. The independent security review of the deployed configuration
is explicitly open, so this record does not report the residual-risk item as
closed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0010](0010-native-authentication.md) | Adds the request-shape rule to the accepted authentication boundary |
| Related | [ADR-0010](0010-native-authentication.md) | Native authentication, credential classes and separate account UI |
| Related | [ADR-0017](0017-session-refresh.md) | Refines this boundary with access/refresh windows, rotation and replay detection |
| Related | [ADR-0036](0036-passkey-browser-boundary.md) | Passkey presentation and WebAuthn calls stay in the Auth UI while the API verifies |
| Related | [ADR-0032](0032-boundary.md) | Auth UI boundary: independent UI with API-owned identity |
| Evidence | `tests/api_v1.rs` (API repository tests) | Browser/native response-shape and origin-check evidence named by the source record |
| Evidence | `tests/contract_api.rs` (API repository tests) | `oneOf` contract, route-table and schema-validation evidence named by the source record |
| Evidence | `api/src/http/api/session_issue.rs` | Shared session issuance helper for browser flows |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Proposed | Not recorded | Implementation-era decision following the A4/`PG-01` finding |
| 2026-11-30 | Accepted (implementation) | Not preserved | The original approving authority and reference were not preserved and are tracked as exception LEGACY-APPROVAL-0015 |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, historical status preserved |

The record remains Accepted. The migration did not reapprove it and did not
demote it. Independent security review of the deployed configuration remains
open as recorded, and the missing original approval provenance requires a
separate owner confirmation or durable approval artifact.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it records the accepted implementation
decision and the evidence its author named. Outstanding items:

- Original approval authority and reference are not preserved (exception
  LEGACY-APPROVAL-0015).
- Independent security review of the deployed proxy configuration remains open.
- The deployment guide requirement to preserve `Origin` and `Sec-Fetch-*` and to
  serve both applications from one origin is an operational dependency, not a
  property the API can enforce alone.
- The API session tests cited here are recorded evidence; this migration did not
  re-run them.
