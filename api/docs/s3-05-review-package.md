# S3-05 independent review package

This package is for a separate security reviewer. Its existence is not approval.

> **Current candidate note (1.7.0):** the current review input is the native
> contract **1.7.0** feature candidate: SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`,
> 234 paths / 287 operations / 126 administrative operations / 363 schemas,
> source revision `498505d`. It is **not published and not
> production-qualified**. Refresh (`POST /api/v1/auth/refresh`), read-only
> configuration/System Doctor and the new administrative review/Artist-merge/
> artwork surfaces are in scope. ADR-0071, ADR-0072 and ADR-0073 are Accepted;
> ADR-0074 is Accepted. The version-specific notes and addenda below retain their
> historical labels.

> **Historical 1.0.0 release-baseline note (2026-11-30):** the native API was
> then at contract baseline `1.0.0` (SHA-256
> `98abbf13982c2ee9bcfccc3a0848b0002308467edefa169c4c79e952cf462f34`). The reset
> from the development-era 1.8.0 revision changed release metadata only; the
> [contract comparison](../design/evidence/implementation/openapi-diff-1.8.0-to-1.0.0.md)
> shows no functional change. Independent review is still **outstanding**.

## Candidate inputs

- Source revision: the working candidate handed to the repository server
  (`498505d` embedded in the current artifact).
- OpenAPI: `openapi/v1/openapi.json`, contract **1.7.0**, SHA-256
  `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`, digest and
  source revision in `openapi/v1/PROVENANCE.json`.
- Gate: `bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py --no-color`.
- Self-assessment: `design/evidence/implementation/security-hardening.md`.
- Architecture: `design/architecture/06-auth-and-security.md`.

## Review scope

Authentication, sessions, magic links, device authorization, cookies/CSRF,
scopes/capabilities, object access, provider/artwork SSRF, path traversal,
upload limits, subprocess lifecycle, audit/logging, Auth UI browser boundary.

## Required reviewer actions

1. Reproduce the full gate and targeted auth/security suites.
2. Inspect the magic-link, device-grant, cookie, CSRF, scope and capability paths.
3. Attempt cross-account reads/mutations, credential replay, approval races and
   cookie/Origin bypasses.
4. Inspect provider URL validation and artwork/media bounds.
5. Review the long-lived playback gap and proposed refresh-token decision before
   any contract addition is accepted.
6. Record findings and required fixes; do not accept this package as approval.

## Known limitations

- No real browser/device/provider/production credentials.
- Auth UI uses sessionStorage-free HttpOnly cookies but has no independent CSP
  review.
- Refresh is published (`POST /api/v1/auth/refresh`; 15-minute access window and
  90-day refresh family, ADR-0017). Residual browser cookie/Origin handling,
  deployed reverse-proxy behaviour and long-duration playback authentication
  remain review questions, not an unimplemented endpoint.
- Synthetic/disposable evidence only.


## 1.7.0 addendum

Review the refresh lifecycle, notification queue, bounded subprocess execution, new administrative inventories and migrations 0043–0047. See [the addendum](../design/evidence/implementation/s3-05-refresh-addendum.md). This package remains **not independently approved**.

## 1.8.0 addendum — browser/native authentication boundary and account lifecycle

Reviewers must assess the following changes on top of the 1.7.0 package.

### New attack surface

| Change | Review question |
|---|---|
| Header-selected session response (`Origin`/`Sec-Fetch-*` ⇒ cookie only) | Can a browser be made to receive the native bearer (header stripping, service worker, proxy)? |
| Cookie-authenticated `POST /auth/refresh` with no body | Is same-origin checking sufficient without CSRF double-submit for this endpoint? |
| Passkey step-up (`/auth/passkeys/step-up/*`) | Can a stolen session alone refresh its own step-up window? Is the assertion bound to the account, RP and origin? |
| `PUT /auth/passkeys/{id}` label | Bounded? No credential material or object id exposed? |
| Native Google flow (`/auth/google/sign-in/nonce|token`) | Nonce one-time/bounded, audience/issuer/signature verified, no account creation, linked-identity-only, disabled accounts rejected? |
| `POST /auth/bootstrap` | One-time digest challenge, no permanent privileged endpoint, replay/expiry, interrupted-run recovery, re-init guard |
| `admin_accounts` lifecycle | Capability + scope both enforced, self/last-admin guards, disablement revokes sessions and automation credentials, no PII/protected ids leaked |
| Public `GET /auth/capabilities` | Does it disclose anything sensitive (origin/rpId only)? |
| Compatibility credentials (`/auth/compatibility-credentials`, `/rest/*`, Jellyfin routes) | Is the 256-bit digest-only credential revocable, account-scoped, rate-bounded, and free of password/plaintext or cross-account leakage? |
| Public shares (`/shares`, `/public/shares/{token}`) | Token entropy/digest, expiry/use budget, scope-only exposure, unavailable/redirected Tracks, no private listener state, revocation, abuse bounds |
| User-state import (`/user-state/*`) | Target-account authorization, digest/idempotency, conflict policy, unresolved review, bounded apply and job cancellation |
| Notification subscriptions/inbox | Interactive-only, channel validation, no secrets or listener data in summaries, delivery status truthful, aggregation/read state |
| Listener state, MQL, playlists, history | Account-scope injection, no cross-account leakage, bounded complexity/pages/ranges, no SQL injection, occurrence identity preserved |
| Metrics and migrate preflight | `operations.read`/`admin_jobs` enforcement, no catalog/PII leakage, preflight read-only and downgrade/checksum refusal |

### Specific negative tests already executed

Browser responses contain no token and set `HttpOnly` cookies; native responses
contain a bearer and set no cookies; cookie refresh from a foreign origin is
`403`; replayed Google nonce is rejected; unlinked Google identity creates no
account; disabled account cannot sign in by session, refresh, passkey, Google or
automation credential; passkey step-up ceremony is one-time; last `admin_accounts`
grant cannot be revoked; a non-capability session is `403` on admin accounts.

### Still required from the reviewer

Independent verification of deployed reverse-proxy header handling, Trusted
Proxy configuration, HTTPS/HSTS behaviour, and the residual risks listed in
ADR-0015. Self-review is not independent review; production exposure remains
unapproved.
