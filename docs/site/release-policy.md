---
title: Release policy & qualification
---

Distribution releases describe a tested combination of components. API contract versions and individual component application versions have independent meanings. The source manifest is not evidence that the images have been published or a system has been qualified.

[Release status](/releases/) is generated from `VERSION` and `versions.lock.json`. The distribution's GitHub releases, immutable image references and qualification evidence determine availability. See [installation](../installation.md) and [upgrades](../upgrades.md) before acting.

Documentation should describe only verified behavior. Development plans, candidates, external blockers and production-qualified functionality must be clearly distinguishable. Do not promote a release or overwrite a published tag just to update the website.

At the first qualified public distribution release, snapshot the relevant Docusaurus docs under that distribution version. Keep the development branch identified separately. Component technical references require exact pinned revisions and digests. Legacy .NET documentation is an independent archive, not an old version of the Rust docs.
