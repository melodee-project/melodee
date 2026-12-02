# C5/C7 residual dependency record

## C5 — portability, MQL and listener state

**Status: historical blocker resolved by the 1.0.0 baseline.** The development-era 1.6.2 published no
playlist, dynamic-playlist, MQL, favorites import/export, listening-history or
concert-playlist endpoints. A fresh path scan found zero paths containing
`playlist`, `mql`, `concert`, `dynamic`, `listening`, `history`, `state` or
`migration`; the only import/export operations are administrative corrections. Search/pagination over the current native catalog and
local draft/MQL inspection are the only independently executable pieces and were
already implemented in C2A/C3.

No C5 command is advertised. Establishing a competing local contract or writing
directly to PostgreSQL would violate the API-only invariant. C5 becomes eligible
when upstream publishes the S4-01/02/03/04 endpoints and their authorization
scopes, with typed schemas and disposable live facilities.

## C7 — distribution and production qualification

**Status: PARTIAL / source-only.** `cargo install --locked --path .` is documented
and the fast gate builds/tests on Linux x86_64. No release artifact, signing,
cross-platform binary, upgrade/rollback or production service qualification has
been performed or published in this session. The repository has no authorization
to publish artifacts.

Reproducible source packaging is implemented as `make package-source`
(`scripts/package-source.sh`, sorted/fixed ownership/timestamp archive with a
SHA-256 sidecar) and documented; it is review/handoff only, not a published
artifact.

Independent C7 readiness check (2026-11-29): two runs with
`SOURCE_DATE_EPOCH=0` produced the identical archive SHA-256
`2e051d00718fa18f297abbaf06321cbfd4d18ee3b1b5c389ac02623bc6f0a459`
(`melodee-cli-0.1.0-source.tar.gz`). The archive excludes `.git`, `target`,
`dist`, `.local`, Python `__pycache__` and `.pyc` files, and no `.env`, private
key, archive, database or real-export file was found in its listing. It contains
`Cargo.lock`, the vendored contract, scripts, docs and design evidence.

The documented source install was exercised with
`cargo install --locked --path . --root /tmp/melodee-install --debug`: it
installed `melodee 0.1.0`, `melodee --version` reported `melodee 0.1.0`, Bash
completion generated successfully, and `melodee artwork show --help` exposed the
new command. Completion output now handles a closed pipe (`| head`) without a
panic. See [docs/installation.md](../../docs/installation.md).

Remaining C7 decisions/qualification: Linux x86_64 and ARM64 artifact matrix,
other operating systems, platform-specific credential storage (currently Linux
`systemd-creds` 256+), binary packaging, checksums/signing, a CI release
workflow, and upgrade/rollback tests. Binary releases, signing, platform matrix
and upgrade/rollback require explicit owner authorization and a supported-platform
decision.

## C2B — legacy verification

No outstanding independently executable C2B item was identified. Schema-1
`legacy verify` remains read-only, synthetic-fixture tested and locally qualified;
server apply/canonical mapping is C5 and remains blocked above.
