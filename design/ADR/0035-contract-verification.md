---
id: ADR-0035
title: "Pinned API artifact and browser-to-CLI proof"
status: Accepted
record_kind: decision
scope: component
components:
  - auth-ui
categories:
  - auth-ui
  - contracts
  - verification
  - testing
summary: "The Auth UI pins the exact OpenAPI artifact and source revision, validates real responses and separates fast tests from live browser-to-CLI proof."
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
  - ADR-0016
related_adrs:
  - ADR-0015
  - ADR-0016
  - ADR-0029
legacy_ids:
  - auth-ui/0004
  - design/adr/auth-ui/0004-contract-verification.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0035. Historical status is preserved; the joint CLI portion remains external as recorded."
---

# ADR 0035 — Pinned API artifact and browser-to-CLI proof

## 1. Context and problem statement

The Auth UI consumes a browser-facing API contract, and its correctness depends on
matching the exact contract the API serves. The legacy record records an accepted
implementation for API `1.0.0` and states that the joint CLI portion remains
external. If the UI generated bindings from an unpinned or assumed contract, or
claimed stronger types than the contract actually provides, it could call routes
that do not exist or silently misinterpret responses. If acceptance relied on
mock-only or report-only evidence, a real browser-to-CLI credential lifecycle
would remain unproven.

The record therefore separates three things: the pinned contract artifact and
source revision, the typed bindings and response validation built from it, and the
live vertical proof (designated A3) that uses a real API, database, isolated SMTP,
HTTPS front door, browser and real CLI credential lifecycle. Existing API/CLI
reports are useful baseline evidence but are not real browser proof.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Pin the exact upstream OpenAPI artifact and source revision | Legacy record, `design/adr/auth-ui/0004-contract-verification.md` | No floating or assumed contract; the pinned artifact is the build input |
| Generate typed client bindings from the pinned artifact | Legacy record; [ADR-0029](0029-openapi-client.md) | Client types derive from the contract rather than being hand-written |
| Validate real responses and document incomplete schemas | Legacy record | Tests exercise actual responses; incomplete schemas are visible, not hidden |
| Do not claim full types where the contract uses generic objects | Legacy record | Type coverage is stated honestly |
| Separate fast deterministic tests from live integration | Legacy record | Fast feedback stays independent of expensive end-to-end prerequisites |
| A3 requires real API, database, isolated SMTP, HTTPS front door, browser and real CLI credential lifecycle | Legacy record | Acceptance requires a full vertical environment, not an injected session or approval shortcut |
| Existing API/CLI reports are baseline evidence, not real browser proof | Legacy record | A report cannot be substituted for the A3 browser proof |
| Fail missing dependencies transparently | Legacy record | The suite reports an honest blocker instead of skipping silently |
| Do not invent routes or silently downgrade security | Legacy record | Missing contract capability is an error, not a workaround |
| Production release remains independently reviewed, provider/client qualified and owner authorized | Legacy record | Release authority is explicit and separate from test results |

## 3. Alternatives considered

The legacy record states the selected approach and several prohibitions but does
not tabulate alternatives. The following comparison is reconstructed from the
recorded requirements; it does not attribute additional owner rationale.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Pin the exact OpenAPI artifact and source revision, generate bindings, validate responses and keep fast tests separate from the live A3 proof | Contract drift is detectable; types are reproducible; the vertical proof is honest about its environment | Requires maintaining the pin and the live environment; A3 is expensive and partly external | Selected; recorded as accepted implementation |
| Consume an unpinned or unspecified contract, or hand-write the client from documentation | Faster to start; no pin maintenance | Contract drift, invented routes and unverified response shapes | Rejected by the pin and no-invented-routes requirements |
| Treat generic contract objects as fully typed | Simpler-looking generated types | Overstates type safety and hides schema gaps | Rejected by the recorded no-full-types rule |
| Run only mock-based or browser-only tests | Fast and fully controlled | Cannot demonstrate a real browser-to-CLI credential lifecycle | Rejected; A3 requires the real stack |
| Use existing API/CLI reports as browser proof | Reuses available evidence | Reports are baseline evidence, not real browser proof | Rejected by the recorded distinction |
| Inject a session or use a direct approval shortcut to simplify A3 | Avoids a full sign-in flow | Defeats the purpose of proving the real credential lifecycle | Rejected by the A3 requirement |

## 4. Decision

The accepted implementation for API `1.0.0`, preserved from the legacy record, is
that the Auth UI:

1. Pins the exact upstream OpenAPI artifact and source revision and generates
   typed client bindings from that pinned artifact.
2. Validates real responses and documents incomplete schemas. It does not claim
   full types where the contract uses generic objects.
3. Separates fast deterministic tests from live integration.
4. Treats A3 as requiring a real API, database, isolated SMTP, HTTPS front door,
   browser and real CLI credential lifecycle, without an injected session or a
   direct approval shortcut.
5. Uses existing API/CLI reports only as baseline evidence, never as real browser
   proof.
6. Fails transparently when required dependencies are missing, and does not invent
   routes or silently downgrade security.
7. Keeps production release subject to independent review, provider/client
   qualification and owner authorization.

The joint CLI portion remains external as recorded and is not implemented by this
record. The contract authority itself is governed by
[ADR-0016](0016-ecosystem-versioning.md), the browser session context by
[ADR-0015](0015-browser-session-boundary.md), and the typed-client approach by
[ADR-0029](0029-openapi-client.md).

## 5. Rationale

The rationale is partly explicit and partly implicit in the record.
Inferred from the recorded decision text: pinning the artifact and source
revision makes the client reproducible and turns contract drift into a detectable
build failure rather than a runtime surprise. Generating bindings from the pinned
artifact keeps
the client aligned with the authoritative contract and avoids hand-written route
guesses. Validating real responses catches mismatches that type generation alone
cannot reveal, while documenting incomplete schemas prevents the UI from
overstating type safety for generic objects. Separating fast deterministic tests
from live integration preserves quick feedback while reserving the expensive
environment for the proof that matters. A3 uses the real stack because a real
browser-to-CLI credential lifecycle is the property being demonstrated; an
injected session or approval shortcut would bypass exactly that property.
Failing on missing dependencies is preferable to a silent skip that would be
mistaken for coverage, and not inventing routes or downgrading security prevents
the UI from hiding a contract gap.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0035-C01 | The Auth UI MUST pin the exact upstream OpenAPI artifact and source revision and MUST build from that pinned artifact. | V01 |
| ADR-0035-C02 | Typed client bindings MUST be generated from the pinned artifact rather than hand-written. | V02 |
| ADR-0035-C03 | Real responses MUST be validated, incomplete schemas MUST be documented, and full types MUST NOT be claimed where the contract uses generic objects. | V02 |
| ADR-0035-C04 | Fast deterministic tests MUST be separated from live integration. | V03 |
| ADR-0035-C05 | A3 MUST use a real API, database, isolated SMTP, HTTPS front door, browser and real CLI credential lifecycle, without an injected session or direct approval shortcut. | V04 |
| ADR-0035-C06 | Missing dependencies MUST fail transparently; routes MUST NOT be invented and security MUST NOT be silently downgraded. | V05 |
| ADR-0035-C07 | Production release MUST remain independently reviewed, provider/client qualified and owner authorized. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- The pinned artifact and source revision make the client build reproducible and
  contract drift detectable.
- Generated bindings keep the UI aligned with the authoritative contract.
- Real-response validation catches schema mismatches that generated types miss.
- Fast tests give quick feedback while the live proof is reserved for the real
  credential lifecycle.
- A3 exercises the actual browser-to-CLI path, so acceptance evidence is relevant
  to the product rather than to mocks.

### Negative consequences and risks

- Maintaining the pin and regenerating bindings is ongoing work whenever the
  contract changes.
- The live A3 environment (real API, database, isolated SMTP, HTTPS front door,
  browser and CLI) is expensive and its joint CLI portion remains external.
- Incomplete schemas remain visible limitations, so some responses stay less
  strongly typed than a consumer might prefer.
- Missing dependencies will deliberately fail the proof, which can block a release
  until the environment is available.

### Compatibility and product behavior

The decision is about how the client is built and verified, not a change to the
API contract. It preserves the browser session behavior of
[ADR-0015](0015-browser-session-boundary.md) and does not alter routes. Existing
API/CLI reports remain useful as baseline evidence but are explicitly not a
substitute for A3 browser proof. Production release remains a separately reviewed
and owner-authorized event.

## 8. Security, privacy and data integrity

The record protects integrity between the UI and the API contract: pinned
provenance and generated bindings prevent the client from drifting to an
unverified schema, and real-response validation detects contract mismatches.
Refusing to invent routes or silently downgrade security keeps missing
capabilities visible instead of producing an insecure substitute. A3 requires the
real HTTPS front door and the real credential lifecycle, including real CLI
credentials, so the proof exercises the actual authentication and transport path
rather than an injected or bypassed one. The isolated SMTP dependency prevents the
proof from using a shared mail service. No secrets are committed by this record;
test environments must use isolated, synthetic credentials and configuration.

## 9. Performance, memory and operational implications

Fast deterministic tests are intended to run routinely, while the live A3 proof
requires a full environment and is therefore slower and more operationally
demanding. That separation keeps ordinary feedback fast without weakening the
acceptance proof. The record states no latency, throughput or resource target and
preserves no measurement. Operationally, the team must be able to stand up the
real API, database, isolated SMTP, HTTPS front door, browser and CLI environment,
and a missing dependency must surface as an explicit failure rather than a silent
skip.

## 10. Implementation, migration and recovery

Implementation records the pinned OpenAPI artifact and its source revision,
generates typed bindings from that artifact, adds real-response validation with
documented schema gaps, and splits the test suite into fast deterministic tests and
the live integration harness. The live harness must provision and verify the real
API, database, isolated SMTP, HTTPS front door, browser and real CLI credential
lifecycle; it must not inject a session or take a direct approval shortcut, and it
must fail transparently when a prerequisite is missing. Existing API/CLI reports
are retained as baseline evidence only. There is no data migration. Recovery from
a broken pin or binding is a Git revert of the pin and regenerated bindings to the
last verified revision. Conformance is not complete until A3 and the release
review have actually been executed and recorded; the joint CLI portion remains
external.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0035-C01 | Inspect the pinned artifact, source-revision record and build inputs; compare them with the upstream contract | The build uses the exact pinned artifact and revision, and drift is detectable | Recorded — implementation described; execution evidence not preserved |
| V02 | ADR-0035-C02, C03 | Regenerate bindings from the pin; run response-validation tests; review schema-gap documentation and type claims | Bindings are generated, real responses validate and generic-object limits are documented | Recorded — no executed evidence preserved |
| V03 | ADR-0035-C04 | Review test targets and run the fast deterministic suite independently of the live environment | Fast tests run without the live prerequisites and are clearly separated | Recorded — no executed evidence preserved |
| V04 | ADR-0035-C05 | Execute the A3 live proof with real API, database, isolated SMTP, HTTPS front door, browser and real CLI credential lifecycle | The full browser-to-CLI lifecycle succeeds without injected sessions or approval shortcuts | Planned / external — the joint CLI portion remains external and no executed evidence is preserved |
| V05 | ADR-0035-C06 | Remove a required dependency and attempt the proof; attempt an unsupported route | The suite fails transparently; no route is invented and security is not downgraded | Planned — no executed evidence preserved |
| V06 | ADR-0035-C07 | Review release approval, provider/client qualification and independent review records | Release is independently reviewed and owner-authorized | Planned — production release remains gated |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0016](0016-ecosystem-versioning.md) | Adds the component-level contract pinning and verification detail that supports ecosystem versioning without overriding it |
| Related | [ADR-0015](0015-browser-session-boundary.md) | A3 exercises the real browser session and cookie boundary rather than an injected session |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | The pinned contract and source revision must be consistent with the ecosystem release/version policy |
| Related | [ADR-0029](0029-openapi-client.md) | The generated typed-client approach is the client-side application of the pinned OpenAPI artifact |
| Related requirement | A3 acceptance item (as cited in the legacy record) | Defines the required real browser-to-CLI credential lifecycle environment |
| Evidence | Existing API/CLI reports (baseline only) | Useful prior evidence, explicitly not real browser proof |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Unknown (pre-migration) | Accepted implementation for API `1.0.0` (legacy state) | Not preserved | The legacy record states an accepted implementation and notes that the joint CLI portion remains external; it does not record the original approval date, decision authority or approval reference. The status is preserved as Accepted without reapproval. |
| 2026-12-05 | Recorded and migrated into the flat ADR repository | Owner instruction for the architectural governance remediation, 2026-12-05 | `date_recorded`; recorded in `design/evidence/adr-migration/OWNER-DECISION.md`; approval gap tracked as exception LEGACY-APPROVAL-0035. No acceptance date or decision authority is inferred. |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is a migrated legacy decision whose
substance and historical status are preserved. Outstanding items are the missing
original approval provenance (exception LEGACY-APPROVAL-0035), the external joint
CLI portion of A3, execution evidence for A3 and the fast-suite separation, and the
independent review, provider/client qualification and owner authorization required
before a production release. The legacy record does not report A3 as executed.
