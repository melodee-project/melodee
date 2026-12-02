# Pinned native API OpenAPI contract

This directory vendors the authoritative upstream artifact **byte-for-byte**.
Do not hand-edit it in this repository.

| Item | Value |
|---|---|
| Upstream repository | `melodee-project/melodee` |
| Upstream revision | commit `0267c458` (no `v1.0.1` tag exists) |
| Source development revision | `f77dba9e…` (`v1.0.0` tag target) |
| Upstream path | `openapi/v1/openapi.json` |
| OpenAPI | `3.1.0` |
| Contract version | `1.0.1` (independent-review remediation candidate) |
| URL major | `1` (`x-melodee-api-major`) |
| SHA-256 | `9241a9ab0606c30518d4d904d4dae1d1ea968414daf2d313c9eb9aaedf8d5281` |
| Size | 440,301 bytes |
| Surface | 159 paths / 183 operations / 76 administrative / 214 schemas |
| Generated types | `src/api/schema.d.ts` via `openapi-typescript 7.13.0` |
| Transition from | `1.0.0`, SHA-256 `98abbf13…` |

The artifact is also served at `GET /api/v1/openapi.json` without
authentication. The integration harness compares the served bytes, the
`X-Melodee-API-Version` header and the `"openapi-1.0.1"` ETag with this artifact.

## Why this pin

API `1.0.1` is the independent-review remediation candidate for the never-published
`1.0.0` release baseline. It changes public-share pagination to stable composite
string cursors and adds a bounded playback-authorization window; the authentication
surface is unchanged. The API repository has not tagged `1.0.1` (the only tag is
`v1.0.0`, which peels to `f77dba9e…`), so the pin is the committed revision
`0267c458`, not a tag. `1.0.1` remains numerically lower than the internal
development-era revisions through `1.8.0`; that reset is intentional under
ecosystem ADR 0010. This application adopted `1.0.1` explicitly, regenerated its
bindings and re-ran the contract gate. Live re-qualification against `1.0.1` is
pending because it is not published or production-qualified. The application does
not select the highest visible version and has no permanent downgrade bypass.

## Drift policy

`npm run contract:check` fails when:

* the vendored SHA-256, byte count, OpenAPI version, contract version or declared
  surface differs from `PROVENANCE.json`;
* a required operation or schema is missing or renamed;
* the administrative-operation count or schema/path/operation totals drift;
* `src/api/schema.d.ts` differs from a fresh generation of the vendored artifact.

A refresh must:

1. copy the new committed upstream artifact with
   `git -C ../melodee-api show <tag-or-sha>:openapi/v1/openapi.json`;
2. verify the upstream revision, byte count, digest and expected surface;
3. update `PROVENANCE.json`, `contracts/API-BASELINE.md`, `release-metadata.json`
   and this file;
4. run `npm run contract:generate` and review additive/removal changes;
5. run the fast gate and the full disposable integration suite;
6. record any schema gap and route an owner-approved fix upstream, never invent a
   route or field in this repository.

Never hand-edit the vendored schema or generated types. Additive response fields
are ignored by the runtime validators; a breaking change needs a new URL major.

## Response validation policy

Generated types document the contract. The network boundary additionally uses
narrow Zod schemas for every response the UI consumes, so a missing required
field fails closed and an unexpected field is ignored. Where the published
schema is incomplete (contacts, identities, sessions), the adapter follows the
committed API DTO and the gap is recorded in
[`../API-BASELINE.md`](../API-BASELINE.md).

## Authentication methods in 1.0.1

The `1.0.1` remediation does not change the authentication surface; these are the
same methods as `1.0.0`.

| Flow | Browser response | Notes |
|---|---|---|
| Magic-link confirm | HttpOnly session + CSRF cookies; no token in JSON | Explicit confirmation; replay is 401/409 |
| Recovery confirm | Cookies; revokes all existing session families | Explicit confirmation; one-time link |
| Passkey sign-in finish | Cookies; no token in JSON | Discoverable credential; one-time flow cookie |
| Google sign-in callback | Cookies; 303 to the configured same-origin return URL | Authorization code + state + nonce + PKCE |
| Bootstrap completion | Cookies; no token in JSON | One-time console challenge; 409 after completion |
| Refresh | Rotated cookies; no token in JSON | Same-origin only; foreign Origin rejected |
| Logout | Clears cookies; revokes the current family | 204 |

Native clients follow the separate bearer contract. The Auth UI never requests,
reads or persists a native bearer.

## Contract observations recorded upstream

* Contacts/identities/sessions response bodies are undocumented in OpenAPI.
* Google link and sign-in share one redirect URI, and the link callback has no
  browser return URL; the Auth UI uses nonce + ID-token linking instead.
* Google capability discovery does not publish the public OAuth client ID.
* Google callback errors are JSON rather than a UI route.
* Unknown authenticated API routes return an empty 404, not the JSON envelope.
* Session revocation does not require recent authentication.
* There is no contact-removal operation.
* The CLI pin predates 1.0.1 and rejects it; joint CLI qualification is pending.

These are reproduced with exact steps in
[`../../design/evidence/MASTER-COMPLETION-AUDIT.md`](../../design/evidence/MASTER-COMPLETION-AUDIT.md).
