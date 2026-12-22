# Versioning and release state

- Application version: `2026.12.11` (`VERSION`, `package.json`).
- Supported native API contract: `1.17.0`
  (`release-metadata.json`, `contracts/openapi/PROVENANCE.json`), artifact
  SHA-256 `62b9fa6e141eb48f19d6a8a4fe965560a818d994f2c974c25568057bd1247362`.
- Design system baseline: Melodee Operations `1.0.0` (historical design
  baseline).
- Release status: `initial-release`; no tagged application release is published.
  The candidate Admin UI image is pending publication and digest pinning in the
  distribution lock for this release.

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
