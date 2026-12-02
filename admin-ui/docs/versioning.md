# Versioning and release state

- Application version: `2026.11.0-rc.0` (`VERSION`, `package.json`).
- Supported native API contract: `1.0.1`
  (`release-metadata.json`, `contracts/openapi/PROVENANCE.json`).
- Design system baseline: Melodee Operations `1.0.0`.
- Release status: `rc-not-production-qualified`; publication `not-published`.

The application and the API are versioned independently. The UI pins the exact
OpenAPI artifact it was generated against and refuses to claim compatibility with
a served contract that hashes differently in System Status. Do not bump the pin
without regenerating types/validators, re-running the matrix generator, running
the full gate and repeating the disposable real-stack acceptance.

Before any publication the owner must explicitly authorize release, deployment
and registry/image operations. The repository does not create commits, tags,
releases or deployments by itself.
