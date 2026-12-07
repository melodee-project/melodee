# Versioning and release state

- Application version: `2026.11.0-rc.0` (`VERSION`, `package.json`).
- Supported native API contract: `1.4.0`
  (`release-metadata.json`, `contracts/openapi/PROVENANCE.json`).
- Design system baseline: Melodee Operations `1.0.0`.
- Release status: `rc-not-production-qualified`; publication `not-published`.

The application and the API are versioned independently. The UI pins the exact
OpenAPI artifact it was generated against. System Status labels that vendored
copy as the Admin UI contract and compares it with the document served by the
running API; a mismatch means the two images were built from different contract
revisions, not that the API is unhealthy. Do not bump the pin
without regenerating types/validators, re-running the matrix generator, running
the full gate and repeating the disposable real-stack acceptance.

Before any publication the owner must explicitly authorize release, deployment
and registry/image operations. The repository does not create commits, tags,
releases or deployments by itself.
