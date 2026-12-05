# Design and acceptance evidence

This directory contains implementation and qualification evidence. It is not
product data and is not served by the application.

| Path | Purpose |
|---|---|
| `implementation/route-operation-capability.md` | Screen → operation → method/path → capability → documentation status |
| `implementation/operation-contracts.json` | Machine-readable operation parameters/bodies/responses from the pinned artifact |
| `implementation/contract-gaps.md` | Exact unresolved contract conflicts, disabled states and upstream corrections |
| `implementation/screen-coverage.md` | All 68 design references accounted for |
| `implementation/visual-review.md` | Reference comparison, deliberate deviations, corrected issues |
| `implementation/test-results.md` | Commands and actual outcomes |
| `implementation/scale-evidence.md` | 500,002-Track synthetic bounded-read evidence |
| `implementation/accessibility-audit.json` | axe route/theme results (122 combinations) |
| `implementation/readiness-audit.md` | Acceptance matrix, phase status, blockers, risks, next steps |
| `screenshots/light`, `screenshots/dark` | 1440×1080 implementation captures, test fixture only |
| `screenshots/responsive` | 1280/1024/768/390 captures for representative views |
| `screenshots/manifest.json` | Route/theme/viewport/file + fixture/API/frontend provenance |

Screenshots are generated from the deterministic test-only fixture API and are
never embedded as application UI. They are visual evidence for review, not a
production qualification claim. No real credentials, private media or production
metadata are included.
