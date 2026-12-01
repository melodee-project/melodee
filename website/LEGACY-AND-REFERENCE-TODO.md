# Follow-up acceptance register

| ID | Deliverable | Status |
| --- | --- | --- |
| W-01 | npm lock, license/advisory review, full build under Node 24 | Closed: lock committed, audit 0 across the full tree, clean `npm ci`, local/preview builds and browser gate pass. See `../design/evidence/website/`. |
| W-02 | Browser/keyboard/visual regression, light/dark, mobile, local search, Mermaid, project base URL | Automated checks pass for both base paths, including keyboard focus, light/dark screenshots and search/Mermaid; owner visual acceptance remains recommended. |
| W-03 | Real exact API artifact import and rendered operation reference | Import tooling present; artifact and interactive reference pending |
| W-04 | Pinned curated component guide import/provenance | Links present; automated sync of sibling guides pending |
| W-05 | Complete legacy static archive, old URLs, redirect/crawl evidence | Open; production build blocked until reviewed |
| W-06 | Configure Actions Pages preview and verify deployment environment | Open; no settings changed |
| W-07 | Owner-approved domain cutover and rollback rehearsal | Open; depends on W-01, W-02, W-05, W-06 |
| W-08 | GitHub social preview and organization branding settings | Upload-ready image supplied; settings not changed |
| W-09 | Release version snapshot, version switcher and compatibility matrix | Wait for first qualified public distribution |
| W-10 | Component-specific social variants, approved Discord link | Optional, owner review |

Do not report any open item as complete merely because the scaffold or documentation exists. Agent changes should reference this register and attach evidence to the distribution's `design/evidence/`.
