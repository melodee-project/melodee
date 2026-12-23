---
id: ADR-0103
title: "Bounded hop-revalidated redirects for manual artwork URL fetching"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - artwork
  - security
  - network
summary: "Manual artwork URL fetching follows up to five HTTP redirects while revalidating scheme, credentials, optional host allowlist, public-IP DNS resolution and pinned sockets on every hop."
date_recorded: "2026-12-22"
date_proposed: "2026-12-22"
date_accepted: "2026-12-22"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-22 session: \"Also fix; I go into a release and enter 'https://coverartarchive.org/release-group/e118b621-fe4c-49a1-a3c4-4ad874dcfd24/front' for the 'Image URL' and click on 'Fetch Artwork' and I see an error\"."
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-22 session."
supersedes: []
superseded_by: []
amends:
  - ADR-0096
amended_by: []
refines: []
related_adrs:
  - ADR-0008
  - ADR-0096
  - ADR-0100
  - ADR-0101
legacy_ids: []
qualification: "Accepted 2026-12-22 by direct owner instruction. Unit tests in api/src/provider_artwork.rs cover hop validation, allowlist/scheme enforcement and redirect limits."
---

# ADR 0103 — Bounded hop-revalidated redirects for manual artwork URL fetching

## 1. Context and problem statement

ADR-0096 enabled public HTTPS URLs for manual artwork fetching while keeping
redirects disabled (`reqwest::redirect::Policy::none()`). In practice, major
public artwork endpoints—most notably Cover Art Archive
(`https://coverartarchive.org/release-group/<id>/front` and
`https://coverartarchive.org/release/<id>/front`)—return `307` and `302`
redirects to `archive.org` and regional `*.archive.org` mirrors. Refusing all
redirects makes ordinary public artwork URLs fail.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Public redirecting artwork URLs such as Cover Art Archive `/front` must work in manual artwork fetch | Owner instruction 2026-12-22 | Manual fetch must follow bounded HTTP redirects |
| SSRF and credential-leakage controls must not be weakened | [ADR-0096](0096-public-https-artwork-image-fetch.md), [ADR-0008](0008-headless-services-and-storage-boundary.md) | Every redirect hop must revalidate HTTPS, no URL credentials, optional `MELODEE_ARTWORK_PROVIDER_HOSTS` allowlist, public-IP DNS resolution and DNS pinning |
| Redirect chains and response bodies must stay bounded | [ADR-0096](0096-public-https-artwork-image-fetch.md), [ADR-0101](0101-configurable-maximum-artwork-image-size.md) | Maximum 5 redirect hops; existing timeout, size bound and decode/derivative pipeline remain |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep redirects disabled on manual artwork URL fetch | Zero redirect handling code | Breaks Cover Art Archive and CDN artwork URLs pasted by administrators | Rejected by owner instruction |
| Enable automatic `reqwest` redirect following | One-line change | Bypasses per-hop SSRF public-IP checks, DNS pinning and `MELODEE_ARTWORK_PROVIDER_HOSTS` enforcement | Rejected |
| Follow up to five redirects manually in `provider_artwork::fetch`, revalidating every hop | Cover Art Archive and standard CDN redirects work while preserving full SSRF protection on every hop | Small amount of explicit redirect-loop code | Selected |

## 4. Decision

1. **`provider_artwork::fetch` follows up to 5 HTTP redirect hops (`3xx` with `Location`).**
   `reqwest`'s built-in redirect following remains disabled (`Policy::none()`).
2. **Every hop is independently validated before connecting.**
   Each `Location` header is resolved against the current URL and passed through
   the same `validate_url` check (HTTPS required for public hosts, no embedded
   URL credentials, optional `MELODEE_ARTWORK_PROVIDER_HOSTS` restriction), fresh
   DNS resolution, public-address verification and pinned socket connection.
3. **Exceeding 5 hops or receiving a missing/malformed/disallowed redirect fails closed.**
   Provider adapter redirect policy (`fetch_for_provider`) remains independently
   configured with its explicit per-provider redirect host list.

## 5. Rationale

Revalidating every redirect hop preserves the exact SSRF boundary established
by ADR-0096 while allowing standard public artwork URLs like Cover Art Archive
`/front` to work seamlessly.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0103-C01 | Manual artwork URL fetch MUST follow at most 5 redirect hops and MUST keep `reqwest::redirect::Policy::none()`. | V01 |
| ADR-0103-C02 | Every redirect hop MUST pass `validate_url`, fresh DNS resolution, public-IP verification and pinned socket binding; redirects to non-public hosts, HTTP downgrades, credentialed URLs or unlisted allowlist hosts MUST be rejected. | V02 |

## 7. Consequences and trade-offs

### Positive consequences

- Cover Art Archive `/front` URLs and CDN-redirected image URLs work directly
  in Admin UI **Upload / URL → Fetch Artwork** and CLI artwork fetch.

### Negative consequences and risks

- Up to 5 additional DNS/HTTP round trips when a URL redirects across hosts.

### Compatibility and product behavior

Additive relaxation of manual artwork URL fetching under `/api/v1`; no schema
or contract shape changes.

## 8. Security, privacy and data integrity

Every hop enforces the same SSRF protections as the initial URL: no credentials
in URLs, HTTPS-only for public hosts, optional allowlist enforcement, public-IP
DNS validation and pinned resolution. Decoded image validation and Storage
Volume persistence are unchanged.

## 9. Performance, memory and operational implications

Bounded to at most 5 hops with the existing 15-second per-request timeout and
`MELODEE_ARTWORK_MAX_BYTES` body cap.

## 10. Implementation, migration and recovery

Implemented in `api/src/provider_artwork.rs` (`fetch`). No database migration
is required.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0103-C01 | `provider_artwork` unit tests | Valid redirects within 5 hops succeed; >5 hops fail closed | Passed in `cargo test --lib` |
| V02 | ADR-0103-C02 | `provider_artwork` unit tests | Redirect to disallowed host is refused; provider adapter policy remains independent | Passed in `cargo test --lib` |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0096](0096-public-https-artwork-image-fetch.md) | Replaces no-redirect restriction on manual artwork URL fetch with bounded, hop-revalidated redirects (max 5 hops) |
| Related | [ADR-0100](0100-artwork-discovery-and-replacement.md) | Provider adapter redirect policy remains separate |
| Related | [ADR-0101](0101-configurable-maximum-artwork-image-size.md) | Per-server `MELODEE_ARTWORK_MAX_BYTES` bound still applies |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-22 | Proposed & Accepted | Project owner | Direct owner instruction to make Cover Art Archive `/front` manual Image URL fetching work |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. No outstanding decisions remain.
