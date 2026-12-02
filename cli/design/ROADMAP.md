# Roadmap and upstream dependency map

Updated 2026-11-30. The [upstream implementation status](https://github.com/melodee-project/melodee/blob/main/api/design/IMPLEMENTATION-STATUS.md)
records S1-01 through S1-05 VERIFIED at packet scope, S1-06 VERIFIED at packet
scope, S3-03 IN_PROGRESS with device grant/absolute consent/self-revoke and
granular scopes implemented, and C6 API contracts complete. Inspected pin:
`480eb9e0082e0fde6e2a4a0942cca86600f2905e`, OpenAPI contract 1.6.2. This is a
reported upstream status plus the CLI-owned live proof, not production
qualification. The native contract has been re-pinned to the official `v1.0.0`
release baseline (0.1.0 baseline reset; development-era 1.x revisions are not
supported public versions).

| CLI milestone | Upstream hinge | State |
|---|---|---|
| C0 Foundation | Design 0.2.0 | **Verified** at gate scope |
| C1 CLI and liveness | Existing `/healthz` | **Verified**; real API covered by the C3 live harness |
| C2A Local draft and inspection | Design/aggregate evidence | **Verified** |
| C2B Legacy validation | Authoritative schema-1 export | **Verified + locally qualified**; no apply |
| C3 First secured client | S1-05 OpenAPI, disposable test credential | **Verified + live-qualified** against a clean disposable API; contract refreshed to 1.6.2 |
| C4 Authentication | S3-03 device grant | **Implemented + disposable-live-qualified**; browser Auth UI/device matrix and independent security review pending; no refresh endpoint |
| C5 State portability and MQL | S4-01 through S4-04 | **Blocked** — no playlist/MQL/state endpoints in 1.6.2 |
| C6 Admin / MQS / reporting | S2-07 and later APIs | **Implemented + disposable-live-qualified** (62/62 positive checks; API-R01–R04 verified) |
| C7 Distribution / production | Full qualification | **Partial** — source install and deterministic archive verified; no published binary, signing, platform matrix or upgrade/rollback |

```mermaid
flowchart TD
  A[S1-04 ingestion verified upstream] --> B[S1-05 secured API]
  B --> C[S1-06 live CLI proof]
  F[C0/C1 CLI foundation verified] --> C
  F --> D[C2A local drafts and inspection verified]
  D --> E[C2B schema-1 verification qualified]
  B --> G[S3-03 native authorization]
  C --> H[C3 verified / C4 device auth]
  G --> H
  E --> I[C5 migration apply]
  H --> I
  H --> J[C6 operations and reports]
  I --> K[C7 production qualification]
  J --> K
```

C3/C4/C6 use the published OpenAPI 1.6.2 artifact and a clean disposable API.
C4 uses the device grant plus a separate magic-link native session and Linux
`systemd-creds`; C5 uses the server-owned MQL/playlist/portability contracts; C6
uses generated operation metadata and granular scope∩capability enforcement.
Browser approval, ARM64 runtime, real-scale/provider qualification and publishing
remain separate.
See [C3-IMPLEMENTATION](evidence/C3-IMPLEMENTATION.md),
[C4-AUTH](evidence/C4-AUTH.md) and [C6-ADMIN](evidence/C6-ADMIN.md).
