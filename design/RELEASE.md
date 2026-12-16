# Release policy

The product version tracks the API component version
([ADR-0045](ADR/0045-product-version-tracks-api.md)): the root `VERSION` and
`versions.lock.json` `distribution_version` always equal the API's SemVer
version, and `scripts/versions.py` enforces the equality. `1.0.0` is the
historical consolidation baseline label, not a qualified release and not a
rule. UI/CLI keep CalVer as internal build identities. A product release still
freezes one exact compatible combination, recorded in `versions.lock.json`,
not a demand that every component share a tag.

Tags are namespaced so a source baseline cannot publish an application release:
root product tags are `v<SemVer>` (for example `v1.0.0`) and component release
tags are `<component>-v<version>` (for example `api-v1.3.0`,
`admin-ui-v2026.11.0`, `cli-v2026.11.0`). A root tag runs source verification
only; it never pushes images, creates a GitHub release or marks the product
production-qualified.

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
   hashes, testable candidate manifest and changelog. The version bump and the
   changelog are one change: root `CHANGELOG.md` gains a
   `## [<version>] - YYYY-MM-DD` section and `api/CHANGELOG.md` gains its
   `## <version>` section. `scripts/versions.py` fails the root gate when the
   root heading is missing, and the API `release-version.py` check does the same
   for the API changelog. After owner-directed image publication, use
   `python3 scripts/release_lock.py pin --digests-file <publish-images-digests.txt>
   --status-note-file <note.txt> --body-file <pr-body.md>` to validate the
   registry-confirmed digests, update only the expected `versions.lock.json`
   image pins/note and open the normal review PR; `release_lock.py verify`
   validates the resulting lock. The tool never pushes to `main`, auto-merges or
   publishes images.
3. Render Compose configuration, inspect multi-arch manifest and pull exact images.
4. Run disposable clean-install/upgrade/restore and all gates in ROADMAP on both
   amd64 and arm64; attach sanitized evidence, including failures and gaps.
5. Resolve open security, licensing and operational blockers. Owner explicitly
   approves qualification status and release scope; no automatic promotion.
6. Publish a tagged distribution archive containing Compose, lock, scripts,
   documentation, checksums and release notes. Release metadata links component
   images; the distribution itself does not need a combined application image.
7. Keep prior supported release bundles and state compatibility policy.

## Verification topology and verified-tree reuse (ADR-0092)

Pull-request verification is consolidated into one aggregate `pr-gate` workflow
run per PR event. `scripts/ci_scope.py` classifies changed paths fail-closed and
selects reusable component workflows (`api`, `admin-ui`, `auth-ui`, `cli`,
`distribution`, `website-verify`) or targeted checks:

- source, build, dependency and test changes run the full affected component
  gate;
- mechanical contract re-vendor changes run contract verification for affected
  consumers (`scripts/contracts.py check`, typecheck/compile and contract tests);
- lock-only changes run the release/lock/version gate;
- documentation changes run distribution and website verification;
- unknown paths and `.github/**`/`scripts/**` CI/release-tooling changes force
  the full matrix.

The separate `analysis` workflow remains a required PR/push security workflow.
On `main`, `verify-main-tree` accepts the PR verification without rerunning the
full matrix only when GitHub API evidence proves exactly one merged PR, an
identical Git tree SHA, and successful trusted `pr-gate` and `analysis` runs for
the PR head; otherwise it fails closed by running the full component and
distribution matrix. The website deployment workflow uses the same verified-tree
decision to skip duplicate prechecks on an identical tree while still building
and deploying the Pages artifact. Tag-triggered `release-verify` remains required
and records the exact tag commit and tree.

CI runs unit tests, lint, real nginx template checks, the synthetic-upstream edge
routing test and real Compose config rendering without pulls, on Python 3.11 and
3.13. It intentionally does not publish releases, images, tags or execute
unqualified code. Local disposable qualification is implemented separately by
`scripts/candidate.py` (immutable snapshot builds, image-ID/label verification,
no publish) and `scripts/qualification.py` (unique project/ports/volumes,
synthetic media, first-run, coherent backup/restore, upgrade/interruption,
extension privileges and authenticated browser journeys). The retained evidence
is sanitized under `design/evidence/qualification/`. External approval remains a
separate owner step, and a dirty development tree is never presented as a
release candidate.
