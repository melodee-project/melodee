# Release policy

The product distribution uses independent semantic versioning. `0.1.0-dev.1` is
the development scaffold; `1.0.0` is a future qualified first product release,
not the API release number. UI/CLI may keep CalVer. A product release freezes
one exact compatible combination, not a demand that every component share a tag.

## Lock manifest

`versions.lock.json` is the authoritative inventory. Each item records intended
repository, source version hint, immutable OCI image reference and its local
Compose interpolation key. `starter` permits null pins and blocks deployment.
`candidate` requires all six digests and explicit opt-in; `qualified` requires
all six digests **plus reviewed evidence**. The script validates syntax and pins,
not the authenticity of qualification. Never edit status merely to pass a check.

Use registry-confirmed OCI index digest for both supported platforms; verify
platform manifests, OCI labels, source revision, version, API contract and trust.
Do not guess SHA-256 digests. Verify provenance/signatures/SBOM and resolve image
licensing before publication. No `latest`, unversioned fallback or legacy package.
Supply-chain controls for CI actions and images must be hardened before release.

## Candidate and release workflow

1. Independently publish approved component images to their GHCR namespaces.
2. Open a reviewed lock update PR with exact source refs, digests and contract
   hashes, testable candidate manifest and changelog.
3. Render Compose configuration, inspect multi-arch manifest and pull exact images.
4. Run disposable clean-install/upgrade/restore and all gates in ROADMAP on both
   amd64 and arm64; attach sanitized evidence, including failures and gaps.
5. Resolve open security, licensing and operational blockers. Owner explicitly
   approves qualification status and release scope; no automatic promotion.
6. Publish a tagged distribution archive containing Compose, lock, scripts,
   documentation, checksums and release notes. Release metadata links component
   images; the distribution itself does not need a combined application image.
7. Keep prior supported release bundles and state compatibility policy.

CI in this starter runs unit tests, lint, real nginx template checks, the
synthetic-upstream edge routing test and real Compose config rendering without
pulls, on Python 3.11 and 3.13. It intentionally does not publish releases,
images, tags or execute unqualified code. A later workflow should run isolated end-to-end qualification
with ephemeral projects, test credentials and synthetic media, preserve only
sanitized evidence, and always clean up only its own resources. External approval
remains a separate step.
