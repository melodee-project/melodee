---
title: API & developer resources
---

The Rust API owns its native contract. The major native path is `/api/v1`; the URL alone does not identify a precise contract revision. Consult the exact selected distribution manifest and API release, not a development-era version string.

## Contract sources

- [API repository](https://github.com/melodee-project/melodee-api)
- [OpenAPI artifact (development branch)](https://github.com/melodee-project/melodee-api/blob/main/openapi/v1/openapi.json) — may change; not a release pin.
- [Downstream handoff](https://github.com/melodee-project/melodee-api/blob/main/docs/downstream-handoff.md)
- [CLI repository](https://github.com/melodee-project/melodee-cli)
- [Auth UI repository](https://github.com/melodee-project/melodee-auth-ui)
- [Admin UI repository](https://github.com/melodee-project/melodee-admin-ui)

The website includes an [API artifact inventory](/api-reference/) that reports whether a verified, pinned OpenAPI document has been imported. No live API calls, API keys, or unauthenticated example mutations are needed to read the documentation.

## Integration principles

- Use the exact versioned contract and generated client types where applicable. Pin the source commit and artifact SHA-256; never hand-edit the imported OpenAPI file.
- Treat required capabilities, credential scopes and supported versions as separate constraints.
- Keep interactive browser credentials within API-owned HttpOnly cookies and respect CSRF/origin checks. Native credentials follow the published native flow.
- Avoid logging tokens, private URLs, share credentials, or account data. A permission denial is not a retryable network error.
- See the API repository for the exact OpenSubsonic and Jellyfin-compatible supported surfaces and version-specific limitations.
