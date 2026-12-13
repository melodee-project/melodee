# Versioning and release state

- Application version: `2026.12.2` (`VERSION`, `package.json`).
- Supported native API contract: `1.7.0`
  (`release-metadata.json`, `contracts/openapi/PROVENANCE.json`), artifact
  SHA-256 `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`.
- Design system baseline: Melodee Operations `1.0.0` (historical design
  baseline).
- Release status: `initial-release`; no tagged application release is published.
  The candidate Admin UI image is pinned in the distribution lock.

The application and the API are versioned independently. The UI pins the exact
OpenAPI artifact it was generated against. System Status labels that vendored
copy as the Admin UI contract and compares it with the document served by the
running API; a mismatch means the two images were built from different contract
revisions, not that the API is unhealthy. Do not bump the pin without
regenerating types/validators, re-running the matrix generator, running the full
gate and repeating the disposable real-stack acceptance.

Before any publication the owner must explicitly authorize release, deployment
and registry/image operations. The repository does not create commits, tags,
releases or deployments by itself.
