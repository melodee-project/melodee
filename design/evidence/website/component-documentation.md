# Component documentation import

> **Historical record (pre-consolidation).** This evidence describes the
> multi-repository layout that was replaced on 2026-12-01 by the consolidated
> `melodee-project/melodee` repository. Paths such as `../melodee-api/` now map to
> `api/`, `admin-ui/`, `auth-ui/` and `cli/` in this repository. It is retained as
> engineering evidence, not as current instructions.


Date: 2026-12-01 (America/Chicago)

## Method

`website/scripts/import-components.mjs` reads exact committed blobs with
`git show <commit>:<path>` from clean sibling checkouts. It imports only
user-facing `README.md`, `CHANGELOG.md` and `docs/` files, copies referenced
images, rewrites relative links to imported guides or the exact GitHub revision,
and records source and output SHA-256 in `website/components/manifest.json`.
`design/`, evidence, fixtures and internal review packages are excluded. The
sidebar is derived from the manifest.

## Imported revisions

| Component | Version | Exact commit | Pages |
| --- | --- | --- | --- |
| `melodee-api` | 1.0.1 | `0267c458207082337d9baf1130deeb65f43c9d4a` | 11 |
| `melodee-cli` | 2026.11.0-rc.1 | `824e49fddb4dcc071fc8e72558aadea224704447` | 7 |
| `melodee-admin-ui` | 2026.11.0-rc.0 | `e0ed63ec61a069159a1482d1ecd11dd480a6a60f` | 8 |
| `melodee-auth-ui` | 2026.11.0-rc.0 | `0bf9bd04697609fc3d8b82eb933b1d1d29e84059` | 10 |
| `melodee-android-app` | 0.1.0-starter | `cb66e26b08441a8e80688f72b3720bb5e30ea6fc` | 2 |
| `meloamp` | 1.5.0 source | `0c3aed5f39ba73b48b9bb9ff00e3ede02c6f56eb` | 3 |

Each component also gets a generated provenance/status index, so the manifest
contains 41 pages plus copied images. One reviewed link repair is recorded for
MeloAmp's upstream README table of contents (`#testing-and-coverage` →
`#test-commands`); it is applied deterministically and recorded in the manifest.

## Status boundaries

The site distinguishes implemented, verified, released and planned capabilities.
The API 1.0.1 remediation candidate is implemented and automatically verified but
not published or production-qualified. CLI/Admin/Auth declare the API 1.0.0
surface; cross-version compatibility with 1.0.1 is **unqualified**. Android and
MeloAmp are independent clients. MeloAmp's `v1.2.0` GitHub release has desktop
artifacts; `v1.3.0` has no assets; `1.5.0` is source-only. No component image pin
or distribution release is claimed.

## Verification

`node scripts/components.test.mjs` validates the manifest, exact commits, source
and output hashes, absence of internal design/evidence imports, front matter,
provenance banners, imported link targets, images and the manifest-derived
sidebar. `npm run prechecks` runs this validation and the production build.
