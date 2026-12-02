# C2B — legacy schema-1 verification evidence

**Packet:** C2B. **Scope:** local inspection/preparation only; no server apply,
no mutation, no canonical resolution.

## Implemented

- `melodee legacy verify FILE` verifies a schema-1 export package:
  - single-root or flat archive layout, member/path/type/size bounds;
  - strict manifest schema, UTC `generatedAt`, exact checksum/count coverage;
  - per-member SHA-256 and exact NDJSON row counts;
  - exact row schemas for the five observed members;
  - evidence relationships (state/play references, kind agreement, known users,
    duplicate evidence IDs, contradictory identity evidence, duplicate state
    keys);
  - a deterministic redacted preparation report and exit 4 on any failure.
- `melodee legacy inspect FILE` remains the structural-only C2A inspector and now
  accepts the authoritative single-root layout.
- No credential, title, identifier or account value is emitted; users are parsed
  only to validate shape and are never imported.

The observed schema, source digest and limitations are recorded in
[LEGACY-SCHEMA-1](LEGACY-SCHEMA-1.md).

## Synthetic verification

`tests/legacy_verify.rs` builds packages at runtime and covers: valid package,
determinism, flat layout, checksum mismatch, count mismatch, unknown schema
fields, duplicate/contradictory evidence, missing/wrong-kind references, unknown
users, unsupported non-empty members, missing members, unknown/duplicate archive
members, invalid manifest version/timestamp/fields, non-ZIP input, repeated play
rows retained, Unicode and quoted titles accepted without echo, credential
sentinel absence, and report field allow-listing.

## Real-resource qualification (read-only)

Command form (the private path is not reproduced in the repository):

```bash
sha256sum <private>/legacy-user-state.zip
melodee legacy verify <private>/legacy-user-state.zip -o json
melodee legacy inspect <private>/legacy-user-state.zip -o json
```

Observed:

| Measure | Result |
|---|---|
| Archive | 306,730 bytes; SHA-256 `ff009fb23f0cc7dfdb7f95d822ea07418b28205d234044e1e27057a7bcaa4d80` (matches upstream reference evidence) |
| `verify` | exit 0; `verified: true`; 0 problems |
| Checksums / counts / schema / evidence | all true |
| Rows | users 3, groups 1, catalog evidence 1,919 (9 artist / 6 release / 1,904 track), entity states 2,290, plays 1,587 |
| Unsupported members | none (seven empty members accepted only because empty) |
| Memory / time | 12.6–13.0 MiB peak RSS over repeated runs; ≈0.15–0.16 s wall |
| `inspect` | exit 0; 12.1–12.4 MiB peak RSS |
| Report privacy | no `@`, titles, usernames, emails or credential values; only fixed keys/aggregates |

This qualifies the verifier against the actual authoritative package. It does
**not** qualify a migration, canonical matching, account mapping or apply; those
remain C5 and require authorized server integration.

## Limits

- Unsigned manifest: integrity proves agreement with the manifest only.
- Seven members have no observed schema; non-empty content fails closed.
- Legacy file-hash and manifest `source` semantics are not interpreted.
- No apply, no server request, no canonical claim.
