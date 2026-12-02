---
title: Components and compatibility
sidebar_label: Components & compatibility
---

Melodee is a single repository of independently versioned components. A source version, a
Git tag, a generated client type or a successful synthetic test is **not** proof that a
component is published, bundled, supported or qualified for production. This page records
what each component actually declares, which documentation revision the website imports and
which compatibility claims are still unqualified.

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

These are separate. For example, the API's `1.0.1` remediation candidate is implemented and
automatically verified, but it is not published or production-qualified, and the distribution
has no immutable image pin for it.

## Component inventory

| Component | Source version | Source path | Component status | Published artifact | Distribution manifest |
| --- | --- | --- | --- | --- | --- |
| [API](/components/melodee-api/) | `1.0.1` | [`api/`](https://github.com/melodee-project/melodee/tree/main/api) | Implemented and automatically verified remediation candidate; not published or production-qualified. | No published `1.0.x` release object. The repository records that `1.0.0` was never published or supported; only a source tag exists. | `source_version` 1.0.1, image not pinned |
| [CLI](/components/melodee-cli/) | `2026.11.0-rc.1` | [`cli/`](https://github.com/melodee-project/melodee/tree/main/cli) | Source candidate; its complete gate and disposable live suite are the qualification authority. | No tag or release. | `source_version` 2026.11.0-rc.1, image not pinned |
| [Admin UI](/components/melodee-admin-ui/) | `2026.11.0-rc.0` | [`admin-ui/`](https://github.com/melodee-project/melodee/tree/main/admin-ui) | Release candidate; not published, deployed, production-qualified or security-reviewed. | No tag or release. | `source_version` 2026.11.0-rc.0, image not pinned |
| [Auth UI](/components/melodee-auth-ui/) | `2026.11.0-rc.0` | [`auth-ui/`](https://github.com/melodee-project/melodee/tree/main/auth-ui) | A0–A10 implemented and verified on a disposable real API 1.0.0 stack; publication, production deployment, live Google, physical authenticators and independent security approval remain external. | No tag or release. | `source_version` 2026.11.0-rc.0, image not pinned |
| [Android app](/components/melodee-android-app/) | `0.1.0-starter` | [`cb66e26b`](https://github.com/melodee-project/melodee-android-app/tree/cb66e26b08441a8e80688f72b3720bb5e30ea6fc) | Implemented and verified against a supplied production instance; Android Auto DHU-verified. Physical-vehicle testing, refresh fault injection, endurance and release signing remain outstanding. | No tag or release. | Independent; not bundled |
| [MeloAmp](/components/meloamp/) | `1.5.0` source changelog | [`0c3aed5f`](https://github.com/melodee-project/meloamp/tree/0c3aed5f39ba73b48b9bb9ff00e3ede02c6f56eb) | Independent desktop client; source and older release history exist, but the distribution has not qualified it. | GitHub release `v1.2.0` has desktop artifacts; `v1.3.0` has no assets; `1.5.0` is source-only. | Independent; not bundled |
| PostgreSQL | `17` | — | Distribution dependency; no coordinated image pin. | No image pin recorded. | `source_version` 17, image not pinned |
| HTTPS edge (nginx) | `1.29` | — | Distribution dependency; no coordinated image pin. | No image pin recorded. | `source_version` 1.29, image not pinned |

The committed distribution manifest is [`versions.lock.json`](https://github.com/melodee-project/melodee/blob/main/versions.lock.json).
Its status is `starter`; every image reference is `null`. Do not invent a tag, digest or
`latest` substitution from this table.

## Compatibility declarations

| Relationship | Declared | Qualified? |
| --- | --- | --- |
| CLI → native API | CLI documents the native API **1.0.0** client surface. | No. The CLI is not verified against API 1.0.1. |
| Admin UI → native API | Generated against API **1.0.0** at `melodee-api` commit `f77dba9ea1b85bece26cb72b19088f3f41087371`. | No. Compatibility with API 1.0.1 is unqualified. |
| Auth UI → native API | Verified on a disposable real API **1.0.0** candidate stack. | Partial: disposable-stack evidence only; no distribution release qualification. |
| Android app → native API | Uses the native API surface described in its repository. | No distribution-level certification. |
| MeloAmp → Melodee API | Desktop client for the Melodee API. | No distribution-level certification. |
| OpenSubsonic clients → API adapter | API documents an OpenSubsonic **1.16.1** surface. | Not a certification for every Subsonic/OpenSubsonic player. |
| Jellyfin clients → API adapter | Music-oriented Jellyfin-compatible subset. | Not a general Jellyfin server replacement and not certified for every client. |

The API repository is authoritative for paths, scopes, capabilities, error semantics and
compatibility operations. This website publishes a pinned [OpenAPI reference](/api-reference/)
generated from the exact imported artifact; it does not infer routes from the original C#
documentation.

## What the distribution still needs

Cross-version compatibility is an open distribution blocker. Before any component can be
called supported, the coordinated stack must record immutable image references and digests,
verify the real component contracts together and reconcile the API 1.0.0 client declarations
with the 1.0.1 remediation candidate. The [release status](/releases/) page reports the
manifest truth; this page does not close those blockers.

For the original C#/.NET implementation, use the [legacy archive](/legacy/) instead. It
describes a separate product line and does not imply an in-place upgrade.
