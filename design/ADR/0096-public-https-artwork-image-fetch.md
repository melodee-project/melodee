---
id: ADR-0096
title: "Public HTTPS image URL fetching for catalog artwork"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
  - cli
  - distribution
categories:
  - artwork
  - providers
  - security
  - api-contract
  - configuration
summary: "Catalog artwork fetch accepts any public HTTPS image URL by default, while an optional configured host allowlist restricts it; redirect, credential, private-address, size and content-type protections remain mandatory."
date_recorded: "2026-12-18"
date_proposed: "2026-12-18"
date_accepted: "2026-12-18"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-18 session: \"I go to Release artwork and enter an image url like https://imgs.search.brave.com/dsdLGw4DeELRCRnPIO7tSnTuYDEA32GRiBXm2MkC4eI/rs:fit:860:0:0:0/g:ce/aHR0cHM6Ly93d3cu/Y29saW5oYXkuY29t/L3dwLWNvbnRlbnQv/dXBsb2Fkcy8yMDEx/LzEyL01lbkF0V29y/ay1CdXNpbmVzc0Fz/VXN1YWwuanBn into the \\\"Provider Artwork URL\\\" and click on \\\"Fetch provider artwork\\\" and an error is shown. I expect to be able to give a URL to an image and that image be downloaded and used as the release cover.\""
status_authority: "Project owner"
status_reference: "Same direct owner instruction in the 2026-12-18 session selecting arbitrary public HTTPS image URLs for catalog artwork acquisition."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0101
  - ADR-0103
refines: []
related_adrs:
  - ADR-0008
  - ADR-0016
  - ADR-0049
  - ADR-0054
legacy_ids: []
qualification: "Accepted on 2026-12-18 as a direct owner instruction. Implemented and verified with provider URL-policy unit tests, API provider-fetch integration tests, Admin UI fetch tests, CLI/API/Admin UI/Auth UI gates, website prechecks and contract regeneration. Not released or production-qualified; real third-party host, terms and rate-limit qualification remains external."
---

# ADR 0096 — Public HTTPS image URL fetching for catalog artwork

## 1. Context and problem statement

`POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` stored artwork by
downloading an image from a URL supplied by an administrator. The implementation
required `MELODEE_ARTWORK_PROVIDER_HOSTS` to name every permitted host and
returned `503 unavailable` when the list was empty. The Admin UI exposed the
same restriction as "Provider Artwork URL" and told operators that only
allowlisted hosts were accepted.

The owner pasted a public Brave image-proxy URL
(`https://imgs.search.brave.com/...`) into Release artwork and received an error.
The expected behavior is simpler: an administrator can give the server a URL to
an image, and Melodee downloads that image and stores it as the artwork through
the existing validation and derivative pipeline. Requiring every CDN, label,
artist site or search proxy host to be configured beforehand made the feature
unusable for ordinary image URLs.

The fetch is an outbound network operation controlled by an authenticated
administrator, so the security boundary still matters. The existing controls
must survive the behavior change: credentials in URLs are refused, redirects are
disabled, only HTTPS is accepted for public hosts, resolved private/loopback/
link-local addresses are rejected, DNS is pinned, responses are bounded to
10 MiB and the decoded image must pass the normal artwork pipeline. A configured
host allowlist should remain available as an explicit operator restriction and as
the way controlled tests may permit loopback HTTP.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| An administrator must be able to enter a public image URL and have it stored as the release cover | Owner instruction 2026-12-18 | Public HTTPS URLs must work without pre-configuring every host |
| Artwork fetch remains restricted to authorized administrators | Existing endpoint capability `admin_catalog` | Keep the capability check and recent-auth/interactive rules unchanged |
| Outbound fetches must resist SSRF and credential leakage | Existing security controls; [ADR-0008](0008-headless-services-and-storage-boundary.md) | Preserve public-address checks, DNS pinning, redirect disabling and URL credential rejection |
| Responses and derivatives must stay bounded and validated | Existing artwork pipeline; [ADR-0049](0049-account-profile-and-avatar.md), [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Retain size/time bounds, content-type checks, `ffprobe` validation and JPEG derivatives |
| No binary objects in the database | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Original and derived bytes stay on Storage Volumes; only metadata in PostgreSQL |
| Existing configured host allowlists must keep working | Backward compatibility; [ADR-0016](0016-ecosystem-versioning.md) | A non-empty `MELODEE_ARTWORK_PROVIDER_HOSTS` remains a restriction |
| API and client descriptions must match behavior | [ADR-0016](0016-ecosystem-versioning.md) | Update operation/schema descriptions and Admin UI/CLI wording; no new operation or breaking response change |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the allowlist mandatory and require operators to list every image host | Narrowest outbound host policy | Continues the reported failure for ordinary image URLs and search/CDN hosts; operators must predict every host | Rejected by the owner instruction |
| Allow arbitrary URLs without SSRF controls | Simplest implementation | Opens loopback, private-network, link-local and metadata-service access; enables credential-bearing URLs and redirect chains | Rejected |
| Allow public HTTPS URLs by default, keep the optional configured allowlist, and preserve all SSRF/bounds controls | Meets the owner's expectation; no configuration for normal public hosts; operators can still restrict to reviewed hosts | The API can reach arbitrary public internet hosts as the administrator; depends on public DNS and network egress | **Selected** |
| Fetch the image in the browser and upload the bytes | No server-side outbound fetch | Cross-origin CORS, browser CSP and mixed-content behavior make many image hosts unusable; bypasses server validation/audit and creates a different upload path | Rejected |

## 4. Decision

1. **Public HTTPS URLs work without configuration.** When
   `MELODEE_ARTWORK_PROVIDER_HOSTS` is unset or empty, the fetch operation accepts
   any public HTTPS URL whose resolved addresses are all public. It MUST NOT
   return `503` merely because no allowlist is configured.
2. **A configured allowlist restricts the operation.** When
   `MELODEE_ARTWORK_PROVIDER_HOSTS` is non-empty, only listed hosts are accepted.
   This preserves operators who deliberately restricted outbound artwork
   acquisition. The list remains comma-separated, lower-cased bare hostnames.
3. **Loopback HTTP stays test-only and explicit.** Public hosts require HTTPS.
   Plain HTTP is accepted only for a loopback host that is explicitly present in
   the configured allowlist. Loopback, private, link-local, multicast, unspecified
   and otherwise non-public destinations are rejected for ordinary requests.
4. **SSRF controls remain mandatory.** URLs with credentials are rejected,
   redirects are disabled, DNS resolution must produce only public addresses
   unless the explicit loopback test-host exception applies, and the resolved
   address is pinned into the request client. A 15-second timeout and at most two
   retries apply.
5. **The artwork pipeline remains the only storage path.** Bodies are bounded to
   10 MiB and must have a JPEG/PNG content type; decoded bytes still pass the
   existing validation, square cropping and 100/250/500 px JPEG derivative
   generation before a revision is published on a Storage Volume.
6. **Client descriptions match the behavior.** The Admin UI presents an image
   URL rather than an allowlist-only provider URL, and the CLI/API documentation
   explains public HTTPS URLs and the optional allowlist. The published operation
   and schema stay compatible under `/api/v1`; only additive description metadata
   and the relaxed request behavior change.

## 5. Rationale

The owner's requirement is to use an image from a URL, not to maintain a
per-deployment host inventory. Public HTTPS with strict destination validation
satisfies that requirement while keeping the operation an administrator-authorized
server-side action. The existing controls already implement most of the SSRF
boundary; the missing behavior was that a host had to be enumerated even when the
operator did not intend to restrict hosts.

Keeping the configured allowlist as an optional restriction preserves existing
deployments that intentionally lock outbound fetches to reviewed providers. It
also gives controlled tests a way to permit a loopback HTTP fixture without
weakening the default public-only policy. Making the browser fetch the image was
not selected because it would duplicate validation and fail on ordinary
cross-origin image hosts.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0096-C01 | `POST /api/v1/admin/artworks/{owner_kind}/{owner_id}/fetch` MUST accept any public HTTPS image URL when `MELODEE_ARTWORK_PROVIDER_HOSTS` is unset or empty, and MUST NOT fail solely because the allowlist is empty. | V01 |
| ADR-0096-C02 | When the configured allowlist is non-empty, artwork fetch MUST accept only listed hosts; public HTTP MUST be rejected, and loopback HTTP MUST be accepted only for an explicitly allowlisted loopback test host. | V02 |
| ADR-0096-C03 | URL credentials MUST be rejected, redirects MUST be disabled, non-public resolved addresses MUST be rejected, DNS MUST be pinned, and the request MUST retain a bounded timeout and retry policy. | V03 |
| ADR-0096-C04 | The response body MUST be bounded to 10 MiB and require a JPEG/PNG content type; bytes MUST still pass artwork validation and derivative generation, and stored originals/derivatives MUST stay on Storage Volumes. | V04 |
| ADR-0096-C05 | Admin UI, CLI and API documentation MUST describe public HTTPS image URLs and the optional allowlist without claiming a required allowlist for ordinary public URLs. | V05 |
| ADR-0096-C06 | The change MUST remain backward-compatible under `/api/v1`: no published operation or schema is removed or redefined, and existing configured allowlists keep their restriction behavior. | V06 |

## 7. Consequences and trade-offs

### Positive consequences

- An administrator can paste a public image URL, including a search-proxy or CDN
  URL, and use it as artist/release/track/playlist artwork without editing
  environment configuration.
- Operators who want a host allowlist still get one by setting
  `MELODEE_ARTWORK_PROVIDER_HOSTS`; existing restricted deployments retain their
  behavior.
- The security boundary stays explicit: only public HTTPS destinations are
  reachable by default, with bounds and validation before publication.

### Negative consequences and risks

- The API can make outbound requests to arbitrary public hosts as an authorized
  administrator. Public-host egress, DNS behavior and upstream availability become
  operational dependencies.
- Public image hosts may rate-limit, return non-image content, require
  authentication, use redirects or change URLs. Those failures remain explicit
  errors rather than being bypassed.
- The response must still be JPEG or PNG and pass the decode/dimension bounds;
  WebP or HTML pages at a URL are rejected until separately supported.
- Public URLs supplied by operators are not curated provider relationships; no
  claim is made about provider terms, rate limits or third-party content rights.

### Compatibility and product behavior

The request and response schemas are unchanged. Existing callers that used an
allowed host continue to work, and callers that passed a public HTTPS host that
was previously refused now succeed. Deployments that previously left the allowlist
empty and expected the operation to be disabled will now have the operation
enabled; that is the direct owner-requested behavior change. The published
operation description and client help are updated as metadata/documentation under
ADR-0016.

## 8. Security, privacy and data integrity

The endpoint remains capability-gated (`admin_catalog`) and is an administrative
mutation. The URL is untrusted input. The server rejects credentials in URLs,
scheme values other than HTTPS (except explicitly allowlisted loopback tests) and
private, loopback, link-local, multicast, unspecified or reserved resolved
addresses. Redirects are disabled so an allowed initial host cannot pivot to a
different destination. DNS resolution is performed before the request and the
first resolved address is pinned for the request to limit rebinding. Response
bytes are capped at 10 MiB, must be JPEG/PNG, and are decoded and bounded by the
existing artwork pipeline. Failed fetches never create artwork rows. Original and
derivative bytes remain storage objects; no binary enters PostgreSQL. The existing
provider circuit records repeated transport/status/content failures per host and
can be reset by an administrator; client-policy rejections such as malformed,
credentialed or non-public URLs do not open the circuit.

## 9. Performance, memory and operational implications

A fetch can block one administrator request for up to the 15-second request
timeout plus bounded retries; image preparation runs in the blocking worker pool
and is not done on the async request thread. Each response is bounded to 10 MiB
and derivative generation retains the existing CPU and temporary-space cost.
Operators should expect outbound HTTPS egress and public DNS resolution from the
API container. No schema, migration, background job or queue is added. The
existing circuit breaker and explicit errors make failures visible without
retrying indefinitely.

## 10. Implementation, migration and recovery

The change is confined to the existing artwork acquisition and presentation
paths:

- `api/src/provider_artwork.rs`: treat the configured list as an optional
  restriction; accept public HTTPS hosts when it is empty; keep loopback HTTP
  gated by an explicit allowlisted loopback host; preserve credential, redirect,
  address, timeout, retry, size and content-type controls.
- `api/src/http/api/artworks.rs`: remove the empty-allowlist `503` gate and update
  the request documentation; keep capability checks and the artwork import
  pipeline, and do not count client-policy rejections toward circuit failures.
- `api/openapi/v1/openapi.json` and generated consumers: update the fetch
  operation and `ArtworkFetchRequest` descriptions; regenerate consumer
  artifacts and provenance.
- Admin UI and CLI: update the fetch control/help text and documentation; the
  request shape remains the same.
- Configuration reference (`docs/configuration.md`, `config/api.env.example`,
  configuration/doctor labels) and provider/operations/component documentation:
  explain that the host list is optional and restricts when set.

No database migration or data rewrite is required. Existing stored artwork and
allowlist configuration require no action. Rollback reverts the policy change and
restores the requirement that the allowlist be configured and match; previously
published artwork remains valid.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0096-C01 | Unit policy test with an empty allowlist and a public HTTPS host plus API coverage that the endpoint no longer returns `503` when the allowlist is empty | Public host policy accepts; endpoint reaches URL validation/fetch rather than "not configured" | Passed: `provider_artwork::tests::public_https_urls_work_without_an_allowlist_and_private_targets_stay_blocked`; `api_v1::provider_artwork_fetch_is_enabled_without_an_allowlist_and_rejects_non_public_targets` |
| V02 | ADR-0096-C02 | Existing and new integration/unit tests with configured allowlist, loopback HTTP, public HTTP and unlisted host | Listed loopback fetch works in tests; unlisted host/public HTTP are rejected; non-empty list still restricts | Passed: `api_v1::provider_artwork_fetch_is_allowlisted_bounded_and_imported`; provider policy unit test |
| V03 | ADR-0096-C03 | Unit tests for URL credentials, schemes and private/literal addresses; existing provider integration checks for suffix spoofing and address policy | Disallowed URLs fail before any image is stored; resolved non-public addresses are rejected | Passed: provider policy unit test, `provider_artwork::address_tests::private_and_special_addresses_are_rejected`, provider integration checks |
| V04 | ADR-0096-C04 | Provider artwork integration test fetches a real synthetic image and verifies stored revision, JPEG derivative and bounds | Image is imported only after validation and derivative publication; oversize/non-image cases remain rejected | Passed: provider integration fetch test; `api_v1` suite 129 tests passed in API prechecks |
| V05 | ADR-0096-C05 | Review of Admin UI copy, CLI help and API/configuration docs; contract drift check for regenerated descriptions | Descriptions match public HTTPS plus optional allowlist behavior | Passed: source review and website prechecks after component-doc import; contract drift check passed |
| V06 | ADR-0096-C06 | `python3 scripts/contracts.py check`, API/CLI/Admin UI gates and operation/schema count checks | No operation/schema removal or incompatible response change; all gates pass | Passed: contract check, API prechecks, Admin UI prechecks, Auth UI gate and CLI gate |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Artwork bytes remain on Storage Volumes; metadata stays in PostgreSQL |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | The change is a backward-compatible behavior addition under `/api/v1`; descriptions are metadata updates |
| Related | [ADR-0049](0049-account-profile-and-avatar.md) | Existing artwork pipeline, revision, derivative and avatar JPEG/PNG constraint precedent |
| Related | [ADR-0054](0054-legacy-multi-image-artwork-ingestion.md) | Primary/additional artwork role semantics remain unchanged |
| Evidence | [provider-artwork.md](../../api/docs/provider-artwork.md) | Operator-facing behavior and limits for artwork URL fetching |
| Evidence | [provider-readiness.md](../../api/design/evidence/implementation/provider-readiness.md) | Existing provider fetch security/qualification assessment |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-18 | Proposed | Project owner | Owner reported that a public image URL was rejected and stated that any URL to an image should be downloadable as the release cover |
| 2026-12-18 | Accepted | Project owner | The same direct owner instruction selects public HTTPS URL fetching with the existing SSRF, bounds and validation safeguards; recorded in `decision_reference` |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The decision is implemented by the change
recorded with it. Outstanding qualification items are real third-party host
behavior, terms and rate limits, and production network/DNS testing with real
public image hosts; the local tests cover the URL policy, loopback allowlist
path, SSRF rejection and artwork publication. No architectural question remains
open in this record.
