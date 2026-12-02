---
title: "Versioning and release state"
sidebar_label: "Versioning"
slug: "/melodee-admin-ui/versioning/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-admin-ui" data-source-path="admin-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/admin-ui">melodee-project/melodee</a> under <code>admin-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.11.0-rc.0</code>. License MIT. Status: release candidate; not published, deployed, production-qualified or security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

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
