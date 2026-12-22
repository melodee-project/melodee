---
title: Components and compatibility
sidebar_label: Components & compatibility
---

Melodee is a single repository of independently versioned components. A source version, a
Git tag, a generated client type or a successful synthetic test is **not** proof that a
component is supported or qualified for production. This page records what each component
actually declares, which documentation revision the website imports and which compatibility
claims are still unqualified. The current distribution is **1.17.0**; its manifest
status is `candidate`, so it is not a qualified release. The 1.17.0 component images are
pending publication to GHCR and pinning by immutable digest in the distribution manifest
for this release.

The website's [component documentation](/components/melodee-api/) is a deterministic import of
selected user-facing files from this repository (paths under `api/`, `admin-ui/`, `auth-ui/`
and `cli/`). Internal `design/`, evidence and review packages are not published.

## Status terms

| Term | Meaning on this site |
| --- | --- |
| Implemented | The repository contains the described code and its own checks exercise it. |
| Verified | The repository records automated or real-environment evidence within the stated scope. |
| Released | A published, immutable artifact exists and its release relationship is reviewed. |
| Qualified | The distribution has verified the component in the real coordinated stack. |
| Planned | Not implemented or not yet accepted for publication. |

These are separate. For example, the API `1.17.0` release is implemented and verified by the
repository gates for local scope; its image publication and lock pin are pending for this
release, while the manifest status remains `candidate`: production qualification remains a
separate owner-authorized gate and no coordinated runtime acceptance exists.

## Component inventory

| Component | Source version | Source path | Component status | Published artifact | Distribution manifest |
| --- | --- | --- | --- | --- | --- |
| [API](/components/melodee-api/) | `1.17.0` | `api/` | MINOR additive release over the published 1.16.0 contract (ADR-0100, ADR-0101); repository gates pass. Image publication and lock pin pending for this release; not production-qualified. | GHCR `ghcr.io/melodee-project/melodee-api:1.17.0`, pending publication and digest pin. | `source_version` 1.17.0, image pin pending |
| [CLI](/components/melodee-cli/) | `2026.12.11` | [`cli/`](../../cli/) | Contract 1.17.0 re-pin with artwork search/provider/lock/restore/exclusion commands, review-only alternatives and the configurable artwork-size limit (ADR-0100, ADR-0101); component gate passes. Live re-qualification against the current contract remains a separate step. | GHCR `ghcr.io/melodee-project/melodee-cli:2026.12.11`, pending publication and digest pin. | `source_version` 2026.12.11, image pin pending |
| [Admin UI](/components/melodee-admin-ui/) | `2026.12.11` | `admin-ui/` | Purpose-aware artwork discovery and replacement, provider status, search batches, locks, revision restore and exclusions, plus the server-configurable artwork-size limit (ADR-0100, ADR-0101); component tests, typecheck and build pass. Not production-qualified. | GHCR `ghcr.io/melodee-project/melodee-admin-ui:2026.12.11`, pending publication and digest pin. | `source_version` 2026.12.11, image pin pending |
| [Auth UI](/components/melodee-auth-ui/) | `2026.12.2` | `auth-ui/` | Version unchanged; API contract artifact re-vendored for 1.17.0 and generated bindings refreshed. Previously verified on a disposable real API stack. Live Google, physical authenticators and independent security approval remain external. | GHCR `ghcr.io/melodee-project/melodee-auth-ui:2026.12.2`, pending republication and digest pin. | `source_version` 2026.12.2, image pin pending |
| [Android app](/components/melodee-android-app/) | `0.1.0-starter` | [`cb66e26b`](https://github.com/melodee-project/melodee-android-app/tree/cb66e26b08441a8e80688f72b3720bb5e30ea6fc) | Implemented and verified against a supplied production instance; Android Auto DHU-verified. Physical-vehicle testing, refresh fault injection, endurance and release signing remain outstanding. | No tag or release. | Independent; not bundled |
| [MeloAmp](/components/meloamp/) | `1.5.0` source changelog | [`0c3aed5f`](https://github.com/melodee-project/meloamp/tree/0c3aed5f39ba73b48b9bb9ff00e3ede02c6f56eb) | Independent desktop client; source and older release history exist, but the distribution has not qualified it. | GitHub release `v1.2.0` has desktop artifacts; `v1.3.0` has no assets; `1.5.0` is source-only. | Independent; not bundled |
| PostgreSQL | `17` | — | Distribution dependency; upstream image pinned by multi-arch index digest. | `docker.io/library/postgres:17`, pinned by digest. | `source_version` 17, image pinned by digest |
| HTTPS edge (nginx) | `1.29` | — | Distribution dependency; upstream image pinned by multi-arch index digest. | `docker.io/library/nginx:1.29`, pinned by digest. | `source_version` 1.29, image pinned by digest |

The committed distribution manifest is [`versions.lock.json`](https://github.com/melodee-project/melodee/blob/main/versions.lock.json).
Its status is `candidate`; all six image references carry immutable multi-arch index
digests, while the 1.17.0 first-party image publication and lock pin are pending for this
release. Publication and pinning are not qualification. The authoritative contract is
`1.17.0` (SHA-256 `62b9fa6e141eb48f19d6a8a4fe965560a818d994f2c974c25568057bd1247362`;
267 paths / 328 operations / 159 administrative operations / 444 schemas). Do not invent a tag, digest or
`latest` substitution from this table.

## Compatibility declarations

| Relationship | Declared | Qualified? |
| --- | --- | --- |
| CLI → native API | Vendors the authoritative API **1.17.0** OpenAPI artifact byte-for-byte (`make contracts-check`). | 1.17.0 images are pending publication and lock pinning; coordinated runtime compatibility is not qualified. |
| Admin UI → native API | Vendors the authoritative API **1.17.0** artifact and generated bindings. | 1.17.0 images are pending publication and lock pinning; coordinated runtime compatibility is not qualified. |
| Auth UI → native API | Vendors the authoritative API **1.17.0** artifact and declares the supported contract range. | 1.17.0 images are pending publication and lock pinning; coordinated runtime compatibility is not qualified. |
| Android app → native API | Uses the native API surface described in its repository. | No distribution-level certification. |
| MeloAmp → Melodee API | Desktop client for the Melodee API. | No distribution-level certification. |
| OpenSubsonic clients → API adapter | API documents an OpenSubsonic **1.16.1** surface. | Not a certification for every Subsonic/OpenSubsonic player. |
| Jellyfin clients → API adapter | Music-oriented Jellyfin-compatible subset. | Not a general Jellyfin server replacement and not certified for every client. |

The API repository is authoritative for paths, scopes, capabilities, error semantics and
compatibility operations. This website publishes a pinned [OpenAPI reference](/api-reference/)
generated from the exact imported artifact; it does not infer routes from the original C#
documentation.

## What the distribution still needs

Cross-version compatibility and runtime qualification remain open distribution blockers. The
manifest records immutable image references and digests, and the three consumers
vendor the same 1.17.0 artifact, but the coordinated stack must still verify the real component
contracts together on the pinned images before any component is called supported. The
[release status](/releases/) page reports the manifest truth; this page does not close those
blockers.

For the original C#/.NET implementation, use the [legacy archive](/legacy/) instead. It
describes a separate product line and does not imply an in-place upgrade.
