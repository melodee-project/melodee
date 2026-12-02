# Independent-review handoff

This handoff lets Gemini 4 Neon and Kimi K3.1 Pro reproduce the corrected
implementation without trusting this report.

## Source identity (uncommitted)

- Branch: `work/audit-remediation-102`
- HEAD: `b076066369f0b1e8b96271b34c5fd0ea03663d49`
- Working tree: **dirty** (105 modified tracked files plus untracked source/test
  files; see `WORKING-TREE-CANDIDATE-MANIFEST.json`)
- API `VERSION` 1.1.0; product `VERSION` 1.0.0
- OpenAPI 1.1.0 SHA-256
  `f31cca80be3f71950c34aebee84e56a4e1c41da9fdbc6e78b87e300af58ba28d`
- Component build-context SHA-256 at capture:
  - api `sha256:9453b4b9640948ce348dc07916b365f85a9b0e673933625e173ef87c317aec82`
  - admin-ui `sha256:8809d7b8c4e57cb951a6f96a6ca872c2e1e6e6e611d62e6a7c24024359cac353`
  - auth-ui `sha256:4a292d3b8d82eba797985f414e5f95a75fe162d049ad8b2766ac4149f7830641`
  - cli `sha256:41de91e73c27ab1c971d0e52c67d68ceff440481f2c3e2ab6748fb8f402c5adb`

Do not run `candidate.py verify --strict` against this dirty tree. After the
owner commits, verify the committed candidate with
`python3 scripts/candidate.py verify --strict` and
`python3 scripts/provenance.py verify --manifest <manifest>`.

## Reproduction commands

```sh
# API (requires a disposable PostgreSQL; the script creates one)
cd api && bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py

# UI
npm --prefix admin-ui run gate
npm --prefix auth-ui run gate

# CLI
python3 cli/scripts/do-prechecks.py
# live systemd-creds (ignored by default)
(cd cli && cargo test --bins credentials::tests::systemd -- --ignored)

# Edge (host has no nginx; use a container wrapper as documented below)
PATH=<nginx-wrapper>:$PATH python3 -m unittest tests.test_edge_routing

# Distribution
python3 -m unittest discover -s tests
python3 scripts/contracts.py check
python3 scripts/versions.py check
python3 scripts/security-route.py check

# Backup/restore
(cd api && bash scripts/dev-db.sh exec python3 scripts/backup_restore_test.py)
```

## Targeted adversarial reproductions

1. **DATA-16** — `bash api/scripts/dev-db.sh run --test api_v1 stream_refuses`
   must pass; manually reproduce by replacing `objects/sha256` with a symlink and
   asserting the server never returns outside bytes.
2. **DATA-02** — `bash api/scripts/dev-db.sh run --test ingest exact_bytes_with_conflicting`
   must show a review on first conflict and two digest owners after resolution.
3. **SEC-16** — `bash api/scripts/dev-db.sh run --test auth_failure_recovery`
   must show rollback and exactly one concurrent redemption.
4. **SEC-04/SEC-05/SEC-18/SEC-20** — `bash api/scripts/dev-db.sh run --test security`
   and the `api_v1` matrix tests listed in `REGRESSION-TEST-MATRIX.md`.
5. **SEC-10** — run `tests/test_edge_routing.py`; HSTS must be present on
   `/auth`, `/auth/login`, `/admin/`, API and 404 responses.
6. **PROD-24/NEW-01** — `python3 -m unittest tests.test_provenance_identity`.
7. **PROD-05/PROD-07** — `bash api/scripts/dev-db.sh run --test api_v1 legacy_10x`
   and `published_contract_documents`.

## nginx container wrapper used here

The host has no `nginx` binary, so the edge test was run with a wrapper that
executes `nginx:1.29.2-alpine` under Docker with host networking and the
disposable prefix mounted at the same absolute path:

```sh
#!/bin/sh
prefix=""; prev=""
for arg in "$@"; do [ "$prev" = "-p" ] && prefix="$arg"; prev="$arg"; done
[ -z "$prefix" ] && exec docker run --rm nginx:1.29.2-alpine nginx "$@"
exec docker run --rm --init --network host -v "$prefix:$prefix" nginx:1.29.2-alpine nginx "$@"
```

## Expected outcomes

- API full gate: `RESULT: PASS`, 35/35 checks.
- Admin UI/Auth UI: gate exit 0.
- CLI: 17/17 checks.
- Root tests: 47/47.
- Edge: 9/9, including HSTS and request correlation.
- Backup/restore: exit 0 with matching digests/media bytes.

## What remains genuinely unqualified

Live Google OIDC, physical WebAuthn, real NAS/NFS profiles, representative
real-media scale, 24-hour endurance, off-host recovery, published multi-arch
artifacts/clean-host install, packaged-CLI container matrix, human assistive
technology. See `EXTERNAL-BLOCKERS.md`.
