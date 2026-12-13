# Acceptance criteria and verification matrix

Status reflects the final candidate's owner-host gate and the recorded
qualification scope. Automated verification is not real-world qualification;
entries marked gated have an exact dependency in
[C3-BLOCKERS](evidence/C3-BLOCKERS.md) or the corresponding upstream packet.

| ID | Observable criterion | Status / evidence |
|---|---|---|
| A-CLI-01 | Locked format/lint/build/test gate, help/version and completions work; no server needed | **PASS** — fmt/clippy/build/test and help/completion tests; gate in [VERIFICATION](evidence/VERIFICATION.md) |
| A-CLI-02 | First profile active, add/switch/show, no duplicate overwrite, config schema rejects invalid or secret fields; atomic write, concurrent writer rejected | **PASS** — duplicate/lock/symlink/unknown-field/bounds/lock tests |
| A-CLI-03 | Health verifies required JSON fields (additive fields ignored), non-OK and bad content type fail, no credentials, no redirects, timeout/body limits; never readiness | **PASS** — loopback tests for MIME, fields, 503, redirect, timeout, 70 KiB body, base path, no auth header; live harness covers real health/status/capabilities |
| A-CLI-04 | JSON stdout parseable, stderr diagnostic and stable exit; no source payloads/secret echoes; safe terminal rendering | **PASS** — JSON/CSV/table tests and control/bidi unit tests |
| A-CLI-05 | Static entries preserve repeated order and quoted/Unicode values; malformed or unknown fields fail; dynamic stays definition not executed | **PASS** — draft tests plus internal preservation test |
| A-CLI-06 | Concert cover intent stays distinct, repeated entries retained, studio default, live explicit, invalid date rejected; no canonical matches claimed | **PASS** — concert tests; `resolved_count` is null |
| A-CLI-07 | Legacy inspector counts JSON/NDJSON without raw credentials; rejects malformed, traversal, link, duplicate, unknown member and bound violations; never extracts | **PASS** — structural tests include traversal, absolute, symlink, duplicate, extra directory, oversized row, read-only |
| A-CLI-08 | Historical MQL wrapper recognized, native grammar/authorization unverified; unsupported version rejected, no query execution | **PASS** — wrapper/raw/invalid-version tests; grammar/execution false |
| A-CLI-09 | Manifest hash/count/schema/evidence verification, exact supported source fields; private account data excluded; unsupported records retained | **PASS** — `legacy verify`; 11 dedicated synthetic tests; authoritative archive exit 0 with 0 problems and aggregate-only report |
| A-CLI-10 | Pinned OpenAPI actual responses; opaque IDs, version bounds, capability discovery, canonical favorite across membership, distinct search results, safe quotes, meaningful errors | **PASS** — pinned OpenAPI 1.0.0, generated 183-operation catalog, C3 mock tests plus shared unit coverage, disposable live checks against the tagged API; upstream S1-06 server tests; see [C3-IMPLEMENTATION](evidence/C3-IMPLEMENTATION.md) |
| A-CLI-11 | Auth revocation, refresh, least privilege, no token leak, scope isolation, protected automation | **PASS for both published credential families** — device grant: eight scopes, absolute URI/consent, no refresh, self-revocation. Interactive session: magic-link native issuance, rotation, one bounded 401 retry, logout. Both use encrypted OS storage. Browser Auth UI/device matrix/independent security review remain external. See [C4-AUTH](evidence/C4-AUTH.md) |
| A-CLI-16 | Reports, jobs, storage, catalog/account administration, artwork/providers and legacy reconciliation via the native API; JSON/CSV/SSE; inventories; metrics; no direct DB | **PASS** — all 126 administrative operations mapped; disposable-live exercise was recorded at the v1.0.0 baseline and 1.7.0 re-qualification is pending; see [C6-ADMIN](evidence/C6-ADMIN.md) and [C6-COVERAGE](C6-COVERAGE.md) |
| A-CLI-17 | Destructive confirmation, stable exit codes, scope versus capability errors, bounded large-report behavior, offline coverage | **PASS** — `--yes` before mutation, `SCOPE_REQUIRED`/`CAPABILITY_REQUIRED`, streamed 600K-row CSV at 14,080 KiB median peak RSS (3 runs); artwork variant 3,247 bytes at 14,424 KiB peak RSS, generated coverage gate |
| A-CLI-12 | Import preview no mutation; ambiguous/missing retained; idempotent replay, resume and revision conflicts, intentional repeats; replace explicit | **PASS** — synthetic preview/apply, conflicts, unresolved references and import modes live-qualified; see [C5-LISTENER-STATE](evidence/C5-LISTENER-STATE.md) |
| A-CLI-13 | Dynamic definition vs snapshot, canonical state, no double-count history, explicit user mapping | **PASS** — dynamic evaluation/snapshot, independent listener facts, idempotent play reporting, explicit mappings live-qualified |
| A-CLI-14 | Admin operations authorize server-side, reports carry metric grain/coverage/version/freshness; no unsafe automatic score-based merge/delete | **PASS** — scope∩capability denial, account guards and report bounds verified; no client-side identity decisions |
| A-CLI-15 | Reviewed dependencies/lock, reproducible builds, supported platform matrix, measured startup and memory, upgrade/install verified | **PARTIAL** — lock/licences/bans/sources/advisories gate, deterministic archives and x86_64 package verified; ARM64 runtime, signing and publication external |
| A-CLI-18 | C5 playlist/MQL/state import-export and C7 distribution | **PASS implementation / PARTIAL qualification** — C5 live-qualified; C7 artifacts prepared, not published |

C2B qualification is local verification of the authoritative export, not a
migration, canonical match or apply. C1 has no real API qualification. C3/C4/C6
live checks use a disposable synthetic API, not a real corpus/production service.
