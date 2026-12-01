# Starter verification — 2026-12-01

Outcome: **initial source overlay prepared; full site build and deployment unverified**.

## Evidence completed in preparation environment

| Check | Result |
| --- | --- |
| Existing repository structure and seven distribution guide filenames inspected | PASS (read-only GitHub inspection) |
| Uploaded official badge read and original bytes copied | PASS (2048 × 2048 RGBA WebP) |
| Social image dimensions and size, website/upload copies | PASS (1280 × 640, < 1 MB; exact copies) |
| Node syntax check for `.mjs`, `.js`, `.cjs` files | PASS |
| JSON and workflow YAML parsing | PASS (syntax only; not executed on GitHub) |
| Dependency-free Node unit tests | PASS 9/9 (Node 22.16.0 in preparation environment) |
| Local and preview `npm run check` | PASS on isolated synthetic repository fixture with the inspected manifest schema and seven guide names; does not qualify the real repo |
| Canonical mode without archive | PASS: refused as intended |
| Output check for 19 expected routes, logo base URL and assets | PASS using synthetic HTML fixtures, NOT a Docusaurus render |
| Reviewed synthetic redirect destination and prefix | PASS; second run refused overwriting existing content |
| npm registry resolution | BLOCKED: EAI_AGAIN for registry.npmjs.org |
| npm lockfile generation, npm ci, npm audit, actual Docusaurus build, browser and accessibility qualification | NOT RUN; registry unavailable |
| GitHub Pages preview, HTTPS/DNS, legacy archive and complete old URL inventory | NOT RUN; existing site left unchanged |
| Exact OpenAPI import | NOT RUN; upstream handoff provenance must be reconciled |

No source repository, deployment, account setting, existing document, tag or package was modified. The ZIP is additive. The website is a candidate and should not be described as production qualified.

The version pins were selected from Docusaurus's published 3.10.2 documentation and the documented local-search theme 0.55.3. Resolve the lockfile and verify peer dependencies and advisories in the target development environment before committing it. If any build/config incompatibility is found, fix it explicitly and record evidence, rather than weakening the checks. The package has no node_modules or fabricated generated lockfile. No full browser screenshot is claimed.

References reviewed: https://docusaurus.io/docs/installation ; https://docusaurus.io/docs/deployment ; https://docusaurus.io/docs/markdown-features/diagrams ; https://github.com/easyops-cn/docusaurus-search-local ; GitHub Pages domain guides linked in CUTOVER.md.
