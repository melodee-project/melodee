---
title: "Versioning and release state"
sidebar_label: "Versioning"
slug: "/melodee-admin-ui/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.11</code>. License MIT. Status: release candidate 2026.12.11; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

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
