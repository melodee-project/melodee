# API design baseline and reconciliation gate

> **Historical baseline (2026-11-30).** This records the OpenAPI `1.0.0`
> artifact retrieved for the original design kit. The current Admin UI pin is
> OpenAPI `1.7.0`, SHA-256
> `f7e61d55f9c4efb021c4e68dbed8ccf15d0de97b321698b8505b635c589156e8`, 799,548
> bytes, 234 paths / 287 operations / 363 schemas / 126 administrative
> operations. The gaps below were the 1.0.0 state; Artist/asset/merge-journal/
> owner-artwork/invitation reads, `admin_providers` enforcement and the
> authenticated principal capability read are resolved in the current contract.
> Keep this file as provenance for the visual baseline, not as current behavior.

Retrieved 2026-11-30 from [melodee-project/melodee api/ OpenAPI](https://github.com/melodee-project/melodee/blob/main/api/openapi/v1/openapi.json).

- Retrieved file: `openapi/v1/openapi.json`
- Git blob SHA: `83f7ea2bbf113a10ab1d6c9bba334416aaed7017`
- Returned `info.version`: `1.0.0`
- Operations with operation IDs in retrieved file: 183
- Design references: 102 unique operation IDs used in screen inventory, including boundary/handoff calls.

**Important:** prior project development reported OpenAPI 1.6.2. The repository connector returned a contract identifying itself as 1.0.0 even when re-read. The design kit therefore maps only the observed contract and explicitly gates features whose current semantics are not established. This is not a downgrade decision, a claim that 1.0.0 is latest, or proof that live endpoints are present. No server or production environment was accessed. Pin and reconcile the actual current committed API before building. The full upstream contract is intentionally not vendored in this design-only kit; obtain it from the authoritative commit and establish a drift gate. `operation-map.json` lists the observed HTTP method/path for referenced operation IDs, not request schema or authorization policy.

## Known boundaries and gaps

| Area | Behavior until verified |
|---|---|
| Current schema version | Reconcile source revision/version/hash and served contract; no assumption of equivalence |
| Global admin audit history / health telemetry | Show only real available report/metric fields and bounded job/event records; no invented uptime, latency, library trend or general activity feed |
| Catalog fields and filters | Use actual returned fields and supported query params; label current-page-only filter; avoid arbitrary patches, universal full-text/faceted filters or fake totals |
| Artist detail / aliases | Artist detail from authorized list/search if no dedicated GET; lock and create alias only where supported; no invented aliases list/delete |
| Virtual Release | Classification/memberships via verified Release operations; no invented standalone virtual list or duplicate audio |
| Review and correction | No arbitrary merge replay or automated acceptance; exact match decision and review resolution; import apply gated if safe dry-run/preview semantics absent |
| Artwork prune / fetch | Confirm current schema, allowed scope and effect; keep maintenance actions gated until understood |
| Schedule retirement | Prior 1.6.x implementation reported retirement retaining history; verify semantics of actual operation before enabling |
| Storage | Volumes/assets operations as documented; no filesystem delete, mount management, fabricated free space or direct move success |
| Device approval | Existing Auth UI handles consent; no global pending-device list presumed; no credential/bearer browser storage |
| Account management | No invented invite/create/delete operation or blanket permission grants |
| Notifications | Use supported delivery/test/inbox/preferences; no webhook or secret config assumed |
| Reports | Actual formats/coverage/date/timezone and supported snapshot kinds; no invented trend or snapshot kind |

See screen-specific limits in `../design/SCREEN-SPEC.md`. The approved concept's decorative/illustrative data must not be interpreted as API evidence.
