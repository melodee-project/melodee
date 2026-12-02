# Pinned API reference import

Date: 2026-12-01 (America/Chicago)

| Item | Value |
| --- | --- |
| Repository | `melodee-project/melodee-api` |
| Exact commit | `0267c458207082337d9baf1130deeb65f43c9d4a` |
| Artifact | `openapi/v1/openapi.json` |
| SHA-256 | `9241a9ab0606c30518d4d904d4dae1d1ea968414daf2d313c9eb9aaedf8d5281` |
| Contract version | 1.0.1 |
| OpenAPI | 3.1.0 |
| Paths / operations | 159 / 183 |

The artifact was imported with `npm run import:api -- …` from a clean checkout.
`reference/api-pin.json` and `static/reference/openapi.json` are committed
together. `prepare.mjs` regenerates `src/generated/openapi-reference.json` from
the pinned bytes and fails on digest/version drift. `/api-reference/` renders the
operations statically, grouped by tag with parameters, request bodies, responses
and security schemes; it makes no live API calls.

`node scripts/openapi.test.mjs` verifies provenance, byte digest, operation
generation, unique anchors and absence of secret material. The rendered page is
covered by the Chromium check (at least 100 operations) and local search.

This is a contract reference for a candidate, not evidence that API 1.0.1 or any
client is published or production-qualified.
