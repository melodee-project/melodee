---
id: ADR-0033
title: "Typed React frontend, static same-origin delivery"
status: Accepted
record_kind: decision
scope: component
components:
  - auth-ui
categories:
  - auth-ui
  - ui
  - frontend
  - deployment
summary: "The Auth UI incrementally adopts strict TypeScript and React Router v7, builds static assets independently and serves behind the shared HTTPS origin."
date_recorded: "2026-12-05"
date_proposed: null
date_accepted: null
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
  - ADR-0015
related_adrs:
  - ADR-0015
  - ADR-0032
legacy_ids:
  - auth-ui/0002
  - design/adr/auth-ui/0002-web-stack.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0033. Historical status is preserved."
---

# ADR 0033 — Typed React frontend, static same-origin delivery

## 1. Context and problem statement

The Auth UI is an existing React application built with Vite and Mantine. The
legacy record records an accepted implementation for API `1.0.0` and addresses two
coupled questions: how the frontend source evolves, and how the built application
is delivered.

The existing JSX code works, but plain JavaScript provides weaker compile-time
checks. A full rebuild to a different stack would discard working code. A
cross-origin deployment would keep the UI separate from the API origin but adds
cookie and CORS complexity. The application is also served alongside the other
product surfaces, so API/callback route precedence and the actual production
security headers matter. The record accepts an incremental typed migration and a
static, same-origin delivery model while leaving owner deployment specifics open.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Preserve React, Vite and Mantine | Legacy record, `design/adr/auth-ui/0002-web-stack.md` | No stack rewrite; effort goes into incremental typing |
| Migrate JSX incrementally to strict TypeScript and React Router v7 | Legacy record | Existing screens continue to work during migration; both modes coexist temporarily |
| Use a lockfile, validated compatible versions, small dependencies and generated contracts | Legacy record; [ADR-0035](0035-contract-verification.md) | Reproducible builds and contract-aligned types |
| Build static assets independently and serve them behind a shared HTTPS origin | Legacy record; [ADR-0015](0015-browser-session-boundary.md) | Static delivery, same-origin cookies, no cross-origin CORS path |
| Establish exact API/callback route precedence and the actual production security headers | Legacy record | Routing and header behavior are deployment concerns that must be verified |
| No production Node server and no mandatory external identity proxy | Legacy record | Delivery remains static behind the existing HTTPS front door |
| Same-origin is preferred, but owner deployment specifics remain open | Legacy record | The architecture is selected; concrete production deployment is an owner decision |
| Validate CSP, cookie paths, deep links, tooling versions and license before release | Legacy record | Release checks are mandatory before claiming readiness |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Preserve React/Vite/Mantine and migrate incrementally to strict TypeScript and React Router v7 | Reuses working code; type safety improves over time; low migration risk | A mixed JSX/TypeScript period; router migration effort; lockfile and dependency upkeep | Selected; recorded as accepted implementation |
| Retain plain JavaScript | Lower immediate migration cost | Weaker compile-time checks and weaker contract-to-code safety | Not selected; recorded as the rejected lower-check option |
| Rebuild the frontend from scratch on a new stack | Could adopt a cleaner design | Throws away working code and its tested behavior | Rejected by the recorded decision |
| Deploy the UI cross-origin from the API | Independent hosting and release cadence | Adds cookie and CORS complexity; weakens the same-origin session model | Not preferred; the record selects same-origin delivery |
| Serve the UI from a production Node server or a mandatory external identity proxy | More server-side control at the edge | Adds a runtime component and a new mandatory dependency for a static application | Rejected by the recorded prohibition |

## 4. Decision

The accepted implementation for API `1.0.0`, preserved from the legacy record, is
that the Auth UI:

1. Preserves React, Vite and Mantine, and migrates JSX incrementally to strict
   TypeScript and React Router v7.
2. Uses a lockfile, validated compatible dependency versions, a deliberately small
   dependency surface and generated contracts.
3. Builds static assets independently and serves them behind a shared HTTPS
   origin, with exact API/callback route precedence and the actual production
   security headers established for that deployment.
4. Uses no production Node server and no mandatory external identity proxy.
5. Prefers same-origin delivery; the owner's deployment specifics remain open.
6. Validates CSP, cookie paths, deep links, tooling versions and license before
   release.

The decision does not change the API contract or the identity boundary recorded in
[ADR-0032](0032-boundary.md); it governs how the browser client is built and
served within the browser session boundary of
[ADR-0015](0015-browser-session-boundary.md). Concrete production deployment
details are explicitly left to the owner.

## 5. Rationale

The legacy record makes the main trade-offs explicit.
Inferred from the recorded decision text: an incremental TypeScript migration
keeps a working application shipping while compile-time checks replace
plain-JavaScript risk. Preserving
React, Vite and Mantine avoids re-implementing tested behavior and avoids a
second stack in the product. A same-origin static deployment keeps browser
cookies on one origin and avoids the additional cookie and CORS handling that a
cross-origin UI would require. The lockfile, validated versions, small dependency
surface and generated contracts reduce build drift and keep the client aligned
with the API contract. The explicit rejections follow from the same reasoning:
plain JavaScript retains weaker checks, a rebuild discards working code, and a
production Node server or mandatory identity proxy adds runtime and security
surface without a recorded need.

The cost is a temporary mixed JSX/TypeScript codebase and an ongoing dependency
and tooling maintenance burden. The record does not claim that the required
release validations were completed.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0033-C01 | The frontend MUST preserve React, Vite and Mantine and migrate JSX incrementally to strict TypeScript and React Router v7. | V01 |
| ADR-0033-C02 | The build MUST use a lockfile, validated compatible versions, a small dependency surface and generated contracts. | V02 |
| ADR-0033-C03 | Static assets MUST be built independently and served behind a shared HTTPS origin. | V03 |
| ADR-0033-C04 | No production Node server and no mandatory external identity proxy may be introduced. | V03 |
| ADR-0033-C05 | Exact API/callback route precedence and the actual production security headers MUST be established and verified for the deployment. | V04 |
| ADR-0033-C06 | CSP, cookie paths, deep links, tooling versions and license MUST be validated before release. | V05 |
| ADR-0033-C07 | The same-origin direction MUST remain selected, and the owner's open deployment specifics MUST be resolved by the owner rather than silently decided by the component. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- Working React screens continue to ship while type coverage increases.
- Strict TypeScript and React Router v7 improve compile-time safety and routing
  consistency over the incremental migration period.
- Same-origin static delivery avoids cross-origin cookie and CORS handling.
- A lockfile, validated versions and generated contracts reduce build drift and
  contract mismatch.
- No production Node server reduces the runtime surface of the Auth UI.

### Negative consequences and risks

- The codebase carries a mixed JSX/TypeScript period while migration is underway.
- Dependency and tooling versions need active maintenance, and the license review
  is a release gate rather than an automatic property.
- Route precedence and production security headers are deployment-specific and
  can regress outside the component's build.
- The owner's deployment specifics remain open, so the architecture is selected
  but production delivery is not fully specified by this record.

### Compatibility and product behavior

The decision preserves existing screens and routing behavior while changing the
implementation language incrementally and the router version. Deep links, cookie
paths and callback routes are compatibility-sensitive and must be validated.
There is no API contract change. Existing browser sessions remain governed by
[ADR-0015](0015-browser-session-boundary.md); this record does not introduce a
cross-origin or server-rendered alternative.

## 8. Security, privacy and data integrity

Same-origin delivery keeps session cookies on the shared HTTPS origin and avoids
the extra cookie and CORS exposure of a cross-origin UI. Removing the production
Node server and any mandatory external identity proxy reduces the number of
runtime components that could mis-handle requests or credentials. The decision
also makes CSP, cookie paths and the actual production security headers explicit
release checks; these are security-relevant properties that the build alone does
not guarantee. The record does not define the session or credential mechanics
themselves, which remain governed by
[ADR-0015](0015-browser-session-boundary.md) and
[ADR-0032](0032-boundary.md).

## 9. Performance, memory and operational implications

The delivered artifact is static, so the production runtime has no Node process
to size, monitor or patch. Client performance is dominated by the React bundle and
the browser, and the record's small-dependency and lockfile constraints limit
unnecessary bundle growth. Builds are reproducible through the lockfile, and
tooling versions are validated as a release check. The legacy record contains no
latency, bundle-size or throughput measurement, so no performance claim is made
here; any such claim requires its own evidence.

## 10. Implementation, migration and recovery

Implementation proceeds incrementally: preserve the React/Vite/Mantine
application, convert JSX to strict TypeScript screen by screen, adopt React
Router v7, maintain the lockfile and validated dependency set, generate client
contracts, and produce static assets for the shared HTTPS origin. Deployment must
then establish route precedence and the real security headers. The release gate
must run the CSP, cookie-path, deep-link, tooling-version and license checks. No
data migration is involved. Rollback is a Git revert to the prior frontend
revision and, for a deployed environment, a redeploy of the previous static
artifact. Conformance is not complete until the release validations in section 11
have actually been executed.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0033-C01 | Build and type-check under strict TypeScript; inspect routing for React Router v7; confirm React/Vite/Mantine remain the stack | Strict type checking passes and the preserved stack is in use | Planned — required before release; no executed evidence preserved |
| V02 | ADR-0033-C02 | Lockfile check, dependency audit and review of generated contract artifacts | Lockfile is authoritative, versions are compatible and the dependency surface is small | Planned — no executed evidence preserved |
| V03 | ADR-0033-C03, C04 | Inspect the production build and deployment: static assets served by the shared HTTPS origin, no Node production server or mandatory identity proxy | Static same-origin delivery with no added runtime proxy/server | Planned — deployment-specific |
| V04 | ADR-0033-C05 | Reproduce API and callback routes in the deployed front door and record the actual security headers | Route precedence is correct and production headers match the intended policy | Planned — owner deployment specifics remain open |
| V05 | ADR-0033-C06 | Run CSP, cookie-path, deep-link, tooling-version and license checks as release gates | All checks pass before release | Planned — no executed evidence preserved |
| V06 | ADR-0033-C07 | Review the deployment decision record with the owner; confirm same-origin remains selected and open specifics are resolved | Owner resolves deployment specifics without a silent component decision | Planned — owner decision outstanding |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0015](0015-browser-session-boundary.md) | The record adds the component-level frontend and static-delivery detail for consuming the browser session boundary; it does not override the session decision |
| Related | [ADR-0015](0015-browser-session-boundary.md) | Same-origin delivery exists to preserve the browser cookie-session model |
| Related | [ADR-0032](0032-boundary.md) | The frontend remains an API consumer under the independent-UI, API-owned-identity boundary |
| Related requirement | API `1.0.0` contract, pinned and validated under [ADR-0035](0035-contract-verification.md) | The generated contracts and client bindings must match the pinned API artifact |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Unknown (pre-migration) | Accepted implementation for API `1.0.0` (legacy state) | Not preserved | The legacy record states an accepted implementation; it does not record the original approval date, decision authority or approval reference. The status is preserved as Accepted without reapproval. |
| 2026-12-05 | Recorded and migrated into the flat ADR repository | Owner instruction for the architectural governance remediation, 2026-12-05 | `date_recorded`; recorded in `design/evidence/adr-migration/OWNER-DECISION.md`; approval gap tracked as exception LEGACY-APPROVAL-0033. No acceptance date or decision authority is inferred. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a migrated legacy decision whose
substance and historical status are preserved. Outstanding items are the missing
original approval provenance (exception LEGACY-APPROVAL-0033), the owner's open
deployment specifics (production routing/header ownership), and the release
validations for CSP, cookie paths, deep links, tooling versions and license, none
of which the legacy record reports as executed.
