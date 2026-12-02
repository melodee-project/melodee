# First coding-agent assignment: website source qualification

> **Status 2026-12-01:** the independently executable website scope is complete
> locally and the GitHub Actions website workflow has deployed the noindex
> project preview at `https://melodee-project.github.io/melodee/`; read-only live
> verification passed. Canonical DNS/domain cutover remains owner-controlled and
> was not performed. See [VERIFICATION.md](VERIFICATION.md).

Use this as the next goal for the Melodee distribution coding agent, after the current distribution review and owner application of the overlay. The repository root remains authoritative. Do not treat this file as permission to publish or mutate any sibling.

## Goal

Establish a fully buildable, tested Docusaurus website candidate in the official `melodee` distribution repository. Preserve the approved logo and source-of-truth documentation model; close every independently executable starter verification gap. Leave the legacy Pages site and production domain untouched.

## Instructions

1. Inspect current committed HEAD, worktree, root AGENTS.md, existing distribution docs, manifest schema, security policies and the starter overlay. Preserve owner and concurrent agent changes. Reconcile the website inventory against actual current docs; do not replace existing operator guides or repeat their instructions in a second source.
2. Merge the README and AGENTS.md snippets from `WEBSITE-STARTER.md` into the root files without removing existing requirements. Use the actual logo provided in `website/static/img/melodee-badge-original.webp`. Keep the initial theme and approved product terminology. Review all displayed capabilities and copy against current evidence; keep candidates visibly marked.
3. Generate `website/package-lock.json` with the documented Node version, review dependencies, peer compatibility, licensing and advisories, run `npm ci`, and commit-ready quality gates. Fix real build defects without disabling broken-link checks or silently widening version constraints. Respect root workflow policy and pin Actions as required. Run full local and project-preview builds; verify exact SSR routes and assets. Capture sanitized evidence.
4. Use an actual browser on both wide and narrow viewports, both light and dark themes. Validate navbar/sidebar, all guide routes, reload/deep links, local search, Mermaid, code blocks, release status, legacy/API pages, focus/contrast, no horizontal overflow, and external authority links. Add repeatable browser regression coverage if feasible and record any external blockers.
5. Reconcile the authoritative committed API contract/digest with upstream handoff documentation. If available and verified, use the import script, record provenance and qualify the reference. Do not invent or use a dirty sibling artifact. Keep component docs linked unless reviewed exact-revision import is available. No live API console or API credentials.
6. Inspect the existing legacy source and live public URL inventory read-only. Prepare a pinned static archive and explicit old-path mapping, verify no collisions, archive link safety under both base paths, and all redirects. If the real legacy export cannot be obtained, keep the canonical gate closed and report the exact blocker. Do not claim archive readiness just to pass the build.
7. Update `website/VERIFICATION.md` and acceptance register with precise actual results; record detailed evidence under `design/evidence/` following project convention. Supply a list of files changed, tests run, exact toolchain and dependency versions, screenshots where appropriate, known gaps, and owner actions. A qualified preview build is not a qualified product release.

## Constraints

- Do not commit, push, deploy, move tags, change GitHub Pages settings, remove or transfer the domain, modify DNS, or change the legacy repository. No unauthorized sibling changes, private data or real media.
- Keep `MELODEE_WEBSITE_DEPLOY` disabled until the owner explicitly approves preview publication. Do not enable canonical mode while the real legacy archive/map is incomplete.
- No speculative unsupported installation instructions, unsafe credential handling, duplicate doc sources or false test evidence.

## Exit criteria

Actual npm lock committed-ready; full Docusaurus local/preview builds passing; real-browser test results and visual evidence; documentation/manifest/agent maintenance contract reconciled; API pin and legacy archive either verified or explicitly blocked; no publication or production changes. Return one concise outcome (COMPLETE for authorized scope or PARTIALLY COMPLETE — external blockers), with durable evidence and the next recommended action.
