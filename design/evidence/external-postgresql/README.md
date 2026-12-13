# External PostgreSQL qualification evidence

> **Historical evidence (2026-12-06).** This page records external-PostgreSQL
> validation of an earlier candidate (API `1.3.0`, migration set 78) and states
> that no images were published, which described that baseline. It is retained
> as history. The current baseline is the `1.7.0` candidate with all six images
> pinned and published; it is still not production-qualified.

Decision: [ADR-0044](../../ADR/0044-external-postgresql.md). Scope: disposable
PostgreSQL 17 and 18 servers only. No owner-managed server, homelab deployment,
container publication or release tag was touched.

Environment: Fedora Linux, Docker Engine 29.10.1, Docker Compose 5.8.0, Rust
1.100.1, API `1.3.0`, PostgreSQL client 18.3 on the host. All passwords and
database names are synthetic; challenge values and credentials are not recorded
in this file.

## Automated external-mode harness

Command:

```sh
python3 scripts/external_db_test.py --versions 17 18 \
  --api-binary api/target/debug/melodee-api
```

Result (2026-12-06, final candidate): `RESULT: PASS (PostgreSQL 17, PostgreSQL 18)`.

For each major the harness used a newly started disposable Docker server and
exercised:

| Check | PostgreSQL 17 | PostgreSQL 18 |
|---|---|---|
| Server starts as an external, separately managed instance | PASS | PASS |
| `db preflight --role migration` reports the actual server major | PASS | PASS |
| Invalid credentials are refused | PASS | PASS |
| Nonexistent database is refused | PASS | PASS |
| Insufficient migration privileges are refused | PASS | PASS |
| Fresh migration set applies and reports current | PASS (78 migrations) | PASS (78 migrations) |
| Runtime grants applied only inside the Melodee database | PASS | PASS |
| `db preflight --role runtime` reports zero inaccessible tables/sequences | PASS | PASS |
| Storage registration | PASS | PASS |
| Administrator bootstrap challenge created | PASS | PASS |
| `/readyz` reports database and storage ready | PASS | PASS |
| `/healthz` reports liveness | PASS | PASS |
| Bootstrap challenge accepted by the running API | PASS | PASS |
| Restart and repeat readiness | PASS | PASS |
| Database outage: liveness stays up and `/readyz` reports 503 | PASS | PASS |
| `system.py db-backup` dump with configured client | PASS (491,181 bytes) | PASS (491,270 bytes) |
| Incompatible PostgreSQL 17 client refused for an 18 server | n/a | PASS |
| `pg_restore` into a separately created empty database | PASS | PASS |
| Restored migration ledger/account and runtime preflight | PASS | PASS |
| Disposable server/database/temp directory removal | PASS | PASS |

The harness does not start the bundled Compose PostgreSQL service. It uses
one-shot PostgreSQL client containers and never prints a URL, password or
bootstrap challenge.

## API suites on both majors

The full database and secured native API suites were run against disposable
servers:

```sh
cd api
MELODEE_TEST_DATABASE_URL='postgres://postgres@127.0.0.1:55433/melodee_test_root' \
  cargo test --test database --locked
MELODEE_TEST_DATABASE_URL='postgres://postgres@127.0.0.1:55433/melodee_test_root' \
  cargo test --test api_v1 --locked
```

| Suite | PostgreSQL 17 | PostgreSQL 18 |
|---|---|---|
| `tests/database.rs` | 87 passed, 0 failed, 1 ignored | 87 passed, 0 failed, 1 ignored |
| `tests/api_v1.rs` | 100 passed, 0 failed | 100 passed, 0 failed |

The ignored test is the pre-existing 550K-row scale qualification and is not
part of ordinary coverage.

## Repository gates

```sh
python3 scripts/do-prechecks.py                 # distribution checks
make -C api prechecks                           # API gate with disposable DB
python3 scripts/do-prechecks.py --components    # all component gates
```

Results:

- Distribution/root checks: PASS (146 unit tests, ADR governance, lint, secret
  scan, versions, contracts, base-image pins, CI hardening, bundled and external
  Compose interpolation, static links and nginx checks).
- API gate: `RESULT: PASS — all checks executed and passed` (37 checks; database,
  ingest, API, security, soak and other suites; one pre-existing reviewed
  artwork-fixture hygiene warning).
- Full component gate: `PASS: 4 component gate(s): api, admin-ui, auth-ui, cli`.

## Explicit limits and not-verified items

- No owner-managed external server, homelab network, TLS private CA, real DNS or
  firewall path was used. Production preflight must be rerun by the operator in
  the real environment.
- Server-level backup/PITR, replication, tuning, monitoring and external major
  upgrades remain the installation owner's responsibility; Melodee only dumps
  and restores its own database.
- Restore timing at real data sizes, off-host retention and encrypted storage
  were not tested. The harness uses synthetic data (about 0.5 MB per dump).
- The outage scenario proves liveness stays up and readiness reports `503` while
  the database is away. It does not assert a specific automatic recovery latency
  after the server returns; the readiness probe is bounded at three seconds, and
  a restarted stack was verified separately.
- The full Compose `install/start/stop` path with published images was not run
  against an external server because no images are published in this baseline.
  Command construction, lifecycle behavior, external Compose rendering and the
  API/binary path were tested; the deployment agent must verify the final
  distribution images and host on the target infrastructure.
- Bundled-mode regression: the bundled Compose topology is unchanged and its
  existing suites/gates passed, but a fresh end-to-end bundled Compose install was
  not repeated in this change.
