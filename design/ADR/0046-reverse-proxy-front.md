---
id: ADR-0046
title: "Reverse-proxy front edge mode"
status: Accepted
record_kind: decision
scope: platform
components:
  - distribution
  - infrastructure
  - api
  - admin-ui
  - auth-ui
  - cli
categories:
  - deployment
  - operations
  - security
summary: "An optional edge mode serves the nginx edge over plain HTTP on a published port behind an operator-operated TLS-terminating reverse proxy, which remains the only public origin; the bundled TLS edge stays the default."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction, 2026-12-06 (SETUP-SERVER.md plan conversation): utilize Caddy's TLS termination and serve raw HTTP from Melodee; the existing Caddy configuration is preserved unchanged."
status_authority: "Project owner"
status_reference: "Same direct owner instruction, 2026-12-06."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0002
related_adrs:
  - ADR-0034
  - ADR-0002
legacy_ids: []
qualification: "Implemented as a compose override (compose.proxy-front.yaml) plus a dedicated nginx template; scripts/system.py selects it via MELODEE_EDGE_MODE=proxy-front; distribution prechecks render the topology. No live homelab qualification yet; that proceeds per design/SETUP-SERVER.md."
---

# ADR 0046 — Reverse-proxy front edge mode

## 1. Context and problem statement

The supported topology ([ADR-0002](0002-origin-and-storage.md)) terminates TLS
at the Melodee nginx edge on 443. Some operators run a reverse proxy they
already manage (for example Caddy) in front of the whole service and expect
the Melodee edge to serve plain HTTP on a LAN port behind it. Forcing the
bundled TLS edge in that position duplicates certificate lifecycle management
or weakens verification (dialing by IP with a certificate for the public
hostname). The owner's homelab runs Caddy as the public origin and targets a
plain HTTP backend port.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Public origin stays the operator proxy's HTTPS hostname | Owner instruction; [ADR-0002](0002-origin-and-storage.md) | The plain listener is never the public origin |
| Bundled TLS edge remains the default | [ADR-0002](0002-origin-and-storage.md) | Mode is explicit; absence resolves to `tls` |
| Browser security behavior unchanged | [ADR-0034](0034-browser-security.md) | Edge keeps asserting `X-Forwarded-Proto https` for the public origin |
| No certificate lifecycle on the Melodee host | Owner instruction | No TLS material required in this mode |
| Operator streaming/keepalive tuning preserved | Owner Caddy configuration | Front proxy keeps its existing settings |

## 3. Alternatives considered

The owner selected the direction directly (front matter); alternatives below
record why they were not retained.

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Point the front proxy at the bundled TLS edge | No product change | Certificate renewal duplicated on the Melodee host; IP-dial verification requires skip-verify | Rejected by owner |
| Serve raw HTTP from the Melodee edge behind the proxy | One number, no TLS on Melodee, proxy untouched | New edge mode must be explicit and documented | Selected |
| Sidecar plaintext bridge container | No template change | Extra infrastructure for one hop | Rejected |

## 4. Decision

1. `MELODEE_EDGE_MODE=proxy-front` selects a compose override that replaces
   the edge listener with plain HTTP on an internal port 8080, published on
   `MELODEE_EDGE_PORT` (default 5000) bound to `MELODEE_BIND_IP`.
2. The override mounts a dedicated nginx template identical to the bundled
   edge template except that it listens on 8080 without TLS directives.
3. The edge continues to set `X-Forwarded-Proto https`, `X-Forwarded-For` and
   `X-Forwarded-Host` for the public origin, so browser security behavior
   (secure cookies, WebAuthn origin) is unchanged.
4. `MELODEE_EDGE_MODE` absent resolves to `tls`; existing installations keep
   their behavior without an edit.
5. The plain listener must never be published to untrusted networks; the
   front proxy is the only public origin.

## 5. Rationale

TLS termination already happens at the operator's proxy; duplicating it on the
Melodee host adds certificate lifecycle cost without adding protection on a
trusted LAN. An explicit mode keeps the secure default intact for everyone
else.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0046-C01 | The plain listener MUST NOT be published to untrusted networks; the front proxy MUST remain the public TLS origin. | V01 |
| ADR-0046-C02 | The edge MUST assert `X-Forwarded-Proto https` in proxy-front mode. | V02 |
| ADR-0046-C03 | Absence of `MELODEE_EDGE_MODE` MUST resolve to the bundled TLS edge. | V03 |

## 7. Consequences and trade-offs

### Positive consequences

- Homelab/operator proxies keep their configuration and streaming tuning.
- No certificate management on the Melodee host in this mode.

### Negative consequences and risks

- The LAN hop is plaintext; it is protected by network trust, exactly as the
  operator's existing front-proxy topology assumes.
- Two edge templates exist; drift between them is a review responsibility.

### Compatibility and product behavior

- Default behavior unchanged; the mode is opt-in. No contract change.

## 8. Security, privacy and data integrity

Credentials still cross the LAN hop; the deployment's network trust boundary
covers it. The public origin, cookie attributes and WebAuthn origin behavior
are unchanged.

## 9. Performance, memory and operational implications

One additional TCP hop terminated at the proxy; keepalive pooling at the proxy
amortizes connection cost. No streaming behavior change.

## 10. Implementation, migration and recovery

Same change: `compose.proxy-front.yaml`,
`config/nginx/default.conf.proxy-front.template`, `scripts/system.py` mode
selection, precheck coverage, documentation. Migration is a `.env` edit plus
restart; recovery is removing the mode and restarting.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0046-C01 | Review of override + deployment docs | Plain port bound to operator IP only | Documented |
| V02 | ADR-0046-C02 | Rendered template retains `proxy.inc` include | `X-Forwarded-Proto https` preserved | Passed (template diff) |
| V03 | ADR-0046-C03 | `scripts/system.py` default + prechecks | Default resolves to bundled edge | Passed |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0002](0002-origin-and-storage.md) | Adds an opt-in front-proxy topology to the same-origin edge/storage boundary. |
| Related | [ADR-0034](0034-browser-security.md) | Browser security behavior is unchanged in this mode. |
| Related | `design/SETUP-SERVER.md` | The homelab deployment using this mode (operator-local; intentionally untracked in this repository). |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed and Accepted | Project owner | Direct owner instruction recorded in front matter. |

## 14. As-built reconstruction and outstanding decisions

None outstanding; live homelab verification proceeds per the deployment plan.