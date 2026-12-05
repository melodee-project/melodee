# ADR migration crosswalk (2026-12-05)

This durable crosswalk records the one-time migration from the former
component ADR directories to the single flat `design/ADR/` repository.
It authorizes exactly the recorded baseline-to-migrated transformation;
later substantive changes to an established decision still require a new
accepted superseding or amending ADR and a reviewed authorization.

- **Authorization:** Owner instruction for the architectural governance remediation, 2026-12-05; see design/evidence/adr-migration/OWNER-DECISION.md and ADR-0006.
- **Baseline ref used for the recorded hashes:** `HEAD`
- **Baseline commit:** `2af786a3cdea36a5f7bf67243b7795d327194531`
- **Machine-readable companion:** [`crosswalk.json`](crosswalk.json)

| Old identifier | New identifier | Old path | New path | Baseline SHA-256 | Migrated SHA-256 |
|---|---|---|---|---|---|
| root/0001 | ADR-0001 | `design/adr/0001-distribution.md` | `design/ADR/0001-distribution.md` | `cf6aa6d5ba30f2fb…` | `db8e6b22c00775ce…` |
| root/0002 | ADR-0002 | `design/adr/0002-origin-and-storage.md` | `design/ADR/0002-origin-and-storage.md` | `8393c1d26f7915c8…` | `102ec393fe25e93c…` |
| root/0003 | ADR-0003 | `design/adr/0003-single-repository-consolidation.md` | `design/ADR/0003-single-repository-consolidation.md` | `15986b95df24bf9b…` | `85c377263fe2d621…` |
| root/0004 | ADR-0004 | `design/adr/0004-automatic-ingest.md` | `design/ADR/0004-automatic-ingest.md` | `da7f18bea0ffbb14…` | `ba01aa9a9555bec7…` |
| root/0005 | ADR-0005 | `design/adr/0005-dynamic-playlist-management.md` | `design/ADR/0005-dynamic-playlist-management.md` | `ec1326f75f2636e8…` | `1e1d47a336f4a8fb…` |
| api/0001 | ADR-0007 | `design/adr/api/0001-canonical-catalog.md` | `design/ADR/0007-canonical-catalog.md` | `78b9ae870bdb4822…` | `b572d6d01591c039…` |
| api/0002 | ADR-0008 | `design/adr/api/0002-headless-services-and-storage-boundary.md` | `design/ADR/0008-headless-services-and-storage-boundary.md` | `d54e53574f063f4f…` | `0869359b0d2a80d5…` |
| api/0003 | ADR-0009 | `design/adr/api/0003-storage-and-ingestion.md` | `design/ADR/0009-storage-and-ingestion.md` | `96cf5e9302d3f9e3…` | `74d9b353a2f3f420…` |
| api/0004 | ADR-0010 | `design/adr/api/0004-native-authentication.md` | `design/ADR/0010-native-authentication.md` | `7d9f0e4f42046328…` | `3c884dc6503de68e…` |
| api/0005 | ADR-0011 | `design/adr/api/0005-query-and-user-state.md` | `design/ADR/0011-query-and-user-state.md` | `8a078bca87d31b8a…` | `f82da3545d214ad0…` |
| api/0006 | ADR-0012 | `design/adr/api/0006-operations-and-delivery.md` | `design/ADR/0012-operations-and-delivery.md` | `6f4972afbfcaba9f…` | `53a4d5303cb88ee6…` |
| api/0007 | ADR-0013 | `design/adr/api/0007-quality-assessment.md` | `design/ADR/0013-quality-assessment.md` | `3ad88861b16d1c3c…` | `77749411f19f8648…` |
| api/0008 | ADR-0014 | `design/adr/api/0008-reporting-by-design.md` | `design/ADR/0014-reporting-by-design.md` | `8e36edb2e6e63b6d…` | `53dfe094b7cef0a4…` |
| api/0009 | ADR-0015 | `design/adr/api/0009-browser-session-boundary.md` | `design/ADR/0015-browser-session-boundary.md` | `c2d828bcaf550565…` | `74866713696be9df…` |
| api/0010 | ADR-0016 | `design/adr/api/0010-ecosystem-versioning.md` | `design/ADR/0016-ecosystem-versioning.md` | `6cda1e9185e22950…` | `a2232de621efbd80…` |
| api/0011 | ADR-0017 | `design/adr/api/0011-session-refresh.md` | `design/ADR/0017-session-refresh.md` | `eef09dedeaa3ed66…` | `ef6b12ca2e527e06…` |
| api/0012 | ADR-0018 | `design/adr/api/0012-ingestion-pipeline-as-built.md` | `design/ADR/0018-ingestion-pipeline-as-built.md` | `ed61cc2e34a86ea7…` | `b863879a4d22ab18…` |
| api/0013 | ADR-0019 | `design/adr/api/0013-mql-engine-as-built.md` | `design/ADR/0019-mql-engine-as-built.md` | `334379e8d1a5b2fe…` | `6deefac7eeac24e1…` |
| api/0014 | ADR-0020 | `design/adr/api/0014-dynamic-playlist-definitions-and-authority.md` | `design/ADR/0020-dynamic-playlist-definitions-and-authority.md` | `3e5c2b27f89cd76e…` | `d1f9030ced42ff5f…` |
| api/0015 | ADR-0021 | `design/adr/api/0015-bounded-dynamic-playlist-evaluations.md` | `design/ADR/0021-bounded-dynamic-playlist-evaluations.md` | `614442183661ba57…` | `d35babcf1e0e5475…` |
| api/0016 | ADR-0022 | `design/adr/api/0016-community-rating-membership.md` | `design/ADR/0022-community-rating-membership.md` | `7e23a583c8437250…` | `c8367ef2000e468e…` |
| api/0017 | ADR-0023 | `design/adr/api/0017-dynamic-playlist-interchange.md` | `design/ADR/0023-dynamic-playlist-interchange.md` | `5d01d8bf1b49908a…` | `244181591eb18ddd…` |
| cli/0001 | ADR-0024 | `design/adr/cli/0001-api-only.md` | `design/ADR/0024-api-only.md` | `0a2673ce282974be…` | `f0e2fc3be85af0b8…` |
| cli/0002 | ADR-0025 | `design/adr/cli/0002-contract-first.md` | `design/ADR/0025-contract-first.md` | `57c906ca882bf7f0…` | `382cc97de3f09066…` |
| cli/0003 | ADR-0026 | `design/adr/cli/0003-security-and-portability.md` | `design/ADR/0026-security-and-portability.md` | `3e49f28095706c88…` | `3b72e24367785caf…` |
| cli/0004 | ADR-0027 | `design/adr/cli/0004-native-cli.md` | `design/ADR/0027-native-cli.md` | `a072ddd7d2c837af…` | `63a506138c696cbb…` |
| cli/0005 | ADR-0028 | `design/adr/cli/0005-legacy-schema-verification.md` | `design/ADR/0028-legacy-schema-verification.md` | `b8d3b45b6d045b91…` | `174fd82f86f73cb8…` |
| cli/0006 | ADR-0029 | `design/adr/cli/0006-openapi-client.md` | `design/ADR/0029-openapi-client.md` | `afbdb1f254679f95…` | `d7aa6a9dfa03a975…` |
| cli/0007 | ADR-0030 | `design/adr/cli/0007-device-auth-and-credential-store.md` | `design/ADR/0030-device-auth-and-credential-store.md` | `0ded212d38844b67…` | `a54d08302e550179…` |
| cli/0008 | ADR-0031 | `design/adr/cli/0008-generated-operation-catalog.md` | `design/ADR/0031-generated-operation-catalog.md` | `ab6fa7a4b4fcb2c0…` | `6c05fe5ba982ffba…` |
| auth-ui/0001 | ADR-0032 | `design/adr/auth-ui/0001-boundary.md` | `design/ADR/0032-boundary.md` | `8a06283c544235a3…` | `1d89349cb8c9f574…` |
| auth-ui/0002 | ADR-0033 | `design/adr/auth-ui/0002-web-stack.md` | `design/ADR/0033-web-stack.md` | `dedcb1f647e454da…` | `aa02dd8672dd2227…` |
| auth-ui/0003 | ADR-0034 | `design/adr/auth-ui/0003-browser-security.md` | `design/ADR/0034-browser-security.md` | `e2e51bb2010d243c…` | `eaa69e0a3b0fe596…` |
| auth-ui/0004 | ADR-0035 | `design/adr/auth-ui/0004-contract-verification.md` | `design/ADR/0035-contract-verification.md` | `7f3010986a8b0fbe…` | `e5d88a20013ee7d7…` |
| auth-ui/0005 | ADR-0036 | `design/adr/auth-ui/0005-passkey-browser-boundary.md` | `design/ADR/0036-passkey-browser-boundary.md` | `a7756b5592d201b2…` | `4098e6ee01f733f5…` |
| auth-ui/0006 | ADR-0037 | `design/adr/auth-ui/0006-release-versioning.md` | `design/ADR/0037-release-versioning.md` | `ff2a00dcbb18de50…` | `940e03e28130eb96…` |
| — | ADR-0006 | `—` | `design/ADR/0006-flat-adr-directory-governance.md` | `—…` | `b480c64132664925…` |

The full hashes are in `crosswalk.json`. The legacy identifiers are also
preserved in each migrated record's `legacy_ids` metadata. Missing legacy
approval metadata is tracked separately in `legacy-exceptions.json`; it is
not fabricated by this migration.
