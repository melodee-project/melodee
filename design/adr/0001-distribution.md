# ADR 0001 — Single official distribution

Status: **superseded by [ADR 0003](0003-single-repository-consolidation.md)** on
2026-12-01. This is a historical record of the pre-consolidation decision: the four
components lived in separate repositories and this repository held only the
distribution. Do not use it as current architecture guidance.

The new primary repository `melodee-project/melodee` assembles four independent
Melodee components with supporting infrastructure. The legacy C# implementation
is `melodee-net`; old `melodee` GHCR namespace is not a component image source.
Android/AA and desktop clients are independent. Docker Compose is the initial
self-hosted delivery mechanism; CLI is standard but on demand. No application
code or source builds in the distribution. Product versions pin tested component
combinations. Tradeoff: more cross-project release coordination in exchange for a
single install and coherent lifecycle. Alternatives: monorepo, custom all-in-one
image, separately documented manual installs; none match the agreed distribution
boundary as well.
