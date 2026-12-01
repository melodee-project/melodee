# Instructions for Melodee distribution coding agents

This is the official **distribution**, not `melodee-api`, `melodee-admin-ui`,
`melodee-auth-ui`, `melodee-cli` or the legacy C# application. Work in this repository
only unless the owner specifically authorizes a sibling change. Do not embed
application code, database models or a second authentication implementation.

## Non-negotiable product direction

- Product and primary repo: `Melodee`, `melodee-project/melodee`. Legacy C# repo:
  `melodee-net`; preserve history and old GHCR references. Do not publish a new
  application image under the old `ghcr.io/melodee-project/melodee` package.
- Four bundled independent components: API, Admin UI, Auth UI, CLI. CLI is
  standard, on demand, API-only. Android/Android Auto and MeloAmp are independent.
- Same-origin HTTPS; API owns identity/authorization, canonical Track/catalog
  identity and storage. Never disable TLS, strip browser-origin headers, seed
  test credentials on a real system, expose DB or bypass upstream authorization.
- Immutable independently versioned component images; no `latest`, guessed
  image tags, fake digest pins or automatic qualification. No source builds for
  normal end-user installation. Distribution releases require real integration.
- `docs/` is user-facing; `design/` is engineering design/PRD/spec/roadmap/ADR/evidence.
  Use Track, not Song, in domain-facing terminology. Use approved Melodee branding.

## Work discipline

Inspect real repository state, component contracts, existing design and status.
Preserve owner edits and use exact committed artifacts. Maintain `design/STATUS.md`
and attach sanitized reproducible evidence. Treat missing images, contracts,
external resources and unsupported tool environments as explicit blockers.
Run `python3 scripts/do-prechecks.py --require-compose` before completion where
available. A local partial gate is not a pass for runtime qualification.

Use disposable resources with a unique project/database/storage namespace and
synthetic media. Guard all cleanup by exact owned resource identities; never
remove global Docker volumes, access production, touch a real music library,
publish packages or change sibling repositories without owner authorization.
Never expose secrets, bootstrap challenges, tokens, raw config or private media
in logs, evidence or commits. Do not commit/push/tag/deploy unless explicitly
requested. No destructive migration/restore without an approved backup/recovery
plan and verified compatibility.

## Initial coding-agent goal

D1 publication is external. Until verified pins exist, do not invent image
references or digests; offline work is limited to static checks, the synthetic
edge routing harness, lifecycle tooling, tests and the documented contract gaps in
`design/STATUS.md`.

Continue D1/D2 from `design/ROADMAP.md` and `design/STATUS.md`. Reconcile actual
upstream committed source state, version contracts and OCI publication. Implement
all independently executable missing distribution code/test work with safe
synthetic fixtures; do not guess unavailable upstream image contracts. Run static
and disposable integration gates if tools/resources exist. Report completed
scope, test evidence, changed files, remaining external blockers and explicit
next steps. Do not mark Melodee 1.0.0 released or production-ready.
