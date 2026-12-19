---
title: API & developer resources
---

The Rust API owns its native contract. The major native path is `/api/v1`; the URL alone does not identify a precise contract revision. The current contract is **1.15.0**. Consult the exact selected distribution manifest and API release, not a development-era version string.

## Contract sources

- [API component](https://github.com/melodee-project/melodee/tree/main/api)
- [OpenAPI artifact (main branch)](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/openapi.json) — the authoritative artifact; may change until a release freezes it.
- [Downstream handoff](https://github.com/melodee-project/melodee/blob/main/api/docs/downstream-handoff.md)
- [CLI component](https://github.com/melodee-project/melodee/tree/main/cli)
- [Auth UI component](https://github.com/melodee-project/melodee/tree/main/auth-ui)
- [Admin UI component](https://github.com/melodee-project/melodee/tree/main/admin-ui)

The website publishes a [rendered native API reference](/api-reference/) generated from a verified, pinned OpenAPI artifact. The current import is contract **1.15.0** from the repository-local artifact `api/openapi/v1/openapi.json` (SHA-256 `8845ba3baac4e8615f55b4a8cf24433c73d53b21eb9eaf2246f0d38ea1c949b9`; 886,753 bytes; 246 paths / 303 operations / 134 administrative operations / 395 schemas). The page is static: it makes no live API calls, needs no credentials and does not enable example mutations. The same page reports the import provenance; a missing or changed artifact fails the website build.

The [component documentation](/docs/site/components/) records component versions, status and compatibility. The CLI, Admin UI and Auth UI all vendor the same **1.15.0** contract artifact as the API. The 1.15.0 images are pending publication and lock pinning for this release, and runtime cross-component compatibility is **not qualified**.

## Integration principles

- Use the exact versioned contract and generated client types where applicable. Pin the source commit and artifact SHA-256; never hand-edit the imported OpenAPI file.
- Treat required capabilities, credential scopes and supported versions as separate constraints.
- Keep interactive browser credentials within API-owned HttpOnly cookies and respect CSRF/origin checks. Native credentials follow the published native flow.
- Avoid logging tokens, private URLs, share credentials, or account data. A permission denial is not a retryable network error.
- See the API component for the exact OpenSubsonic and Jellyfin-compatible supported surfaces and version-specific limitations.
