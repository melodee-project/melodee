---
title: "Release, upgrade and rollback"
sidebar_label: "Release & upgrade"
slug: "/melodee-auth-ui/release-and-upgrade/"
custom_edit_url: null
---

<div class="component-provenance" data-component="melodee-auth-ui" data-source-path="auth-ui">
<strong>Imported component documentation.</strong> Source: <a href="https://github.com/melodee-project/melodee/tree/main/auth-ui">melodee-project/melodee</a> under <code>auth-ui/</code>. No source commit is pinned; the exact imported content is recorded by SHA-256 in the component manifest. Version <code>2026.12.2</code>. License MIT. Status: A0–A10 implemented and verified on a disposable real API stack; container image published to GHCR with a pinned digest; not independently security-reviewed. This is the component's documentation, not proof of a distribution release or production qualification.
</div>

## Versioning

The Auth UI uses Calendar Versioning `YYYY.M.PATCH` (unpadded month, patch from
zero), independently of the API's Semantic Versioning. The current application
version is `2026.12.2` with release status `initial-release`; no tagged
application release is published, the candidate image is pending republication
and digest pinning in the distribution lock for this release, and no tag, push
or deploy is authorized by this document. The supported API contract is declared separately in
`release-metadata.json`:

```json
"supportedApiContract": ">=1.0.0 <2.0.0"
```

Required capabilities are declared in the same file. The vendored contract
baseline is `1.17.0` (SHA-256 `62b9fa6e…`). Do not infer API compatibility from the
CalVer value.

## Candidate build

```sh
SOURCE_REVISION="$(git rev-parse HEAD)" bash scripts/release-build.sh
```

The script runs the ordinary gate, builds a local OCI image with version,
revision, contract and release-status labels, verifies the labels and prints the
emitted `/version.json`. It does **not** tag, push, publish or deploy.

Container verification without a release:

```sh
bash scripts/verify-container.sh
```

## Upgrade

1. Read the new image's `/version.json` and OCI labels.
2. Confirm its `supportedApiContract` includes the API in service.
3. Back up PostgreSQL and the API's protected-object volume.
4. If the API contract changed, deploy API and UI together.
5. Replace the UI container with the new image digest; the UI is stateless.
6. Verify `/version.json`, headers, sign-in, one account mutation and logout.

## Rollback

Keep the previous image digest and configuration. Roll back by starting the
previous image; no UI database migration exists. Do not roll back only one side
of an incompatible API/UI contract change. Sessions and cookies are owned by the
API; a UI rollback does not revoke them.

## Release evidence

A release requires the ordinary gate, the disposable live suite, container
verification, owner authorization and independent security review. A passing
mock or static build is not production qualification.
