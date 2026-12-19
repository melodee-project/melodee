---
title: "Versioning and release state"
sidebar_label: "Versioning"
slug: "/melodee-admin-ui/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.10</code>. License MIT. Status: release candidate 2026.12.10; container image published to GHCR with a pinned digest; not independently production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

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
